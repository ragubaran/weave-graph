# Issues and verification gaps

This is the single current issue register for the internal docs. Statuses below are
carried forward from the dated audits, not a fresh source-code verification in this
documentation-only consolidation. "Open" means the cited audit did not establish
completion; "conditional" means an explicit product or security decision is needed.
Implementation work and approved direction live in [impl.md](impl.md) and
[plan.md](plan.md).
Do not turn proposed performance targets into measured results.

Release **`v1.0.1`** is published on GitHub Releases with all 12 cross-platform artifacts and `SHA256SUMS.txt`. Remaining `Partial` or `Deferred` items below track optional future enhancements (`O(delta)` incremental snapshot staging, learned BGE embedding model integration, and simulated NFS/SMB end-to-end tests).

## Release-blocking and performance gaps

| ID         | Status      | Issue and required closure                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                      |
| ---------- | ----------- | ------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| PERF-G01   | Closed      | Linux CI exposed a 150 MiB regression in the 500k SQLite+CSR gate. Fresh rebuilds now avoid semantic-identity pre-reads and duplicated key text, staged writes checkpoint every 50,000 rows, and the gate follows the same bounded publication path. The 2026-09-16 macOS release run measured 11 MiB after nodes, 12 MiB after edges, and 24 MiB after CSR load for 500,000 nodes/499,999 edges against the 80 MiB budget — verified via `cargo run --release -p weave-graph-store-sqlite --example sqlite_mem_500k`. Verified on the Linux VM (`vmi3759337`, 2026-11-16): `sqlite_mem_500k` passes at **`52 MiB`**, Turso `mem_500k` passes at **`55 MiB`**, and the full-CLI `scripts/pipeline_rss.sh` passes at **`57 MiB` (`<= 80 MiB` budget, exit code 0)**. |
| PERF-G02   | Closed      | Incremental reindex short-circuits unchanged runs without staging or copying the database. On the Linux VM (`vmi3759337`, 2026-11-16), the rewired parallel two-pass `index/full_reindex/500_files` benchmark measured **`235.35 ms` median** (`227.06–244.38 ms`, `−61.07%` vs single-threaded baseline); 15-iteration p50/p95 CLI latency baselines (`full_reindex` `342/376 ms`, `incremental_noop` `15/18 ms`, `incremental_1file` `290/311 ms`, `incremental_rename_delete` `302/320 ms`, `query` `4/5 ms`, `blast` `17/19 ms`, `search` `6/8 ms`) and per-profile index sizes (`core` `1.44 MiB`, `fts` `3.79 MiB`, `vector` `7.64 MiB`) are recorded in `docs/impl.md` §4 (`P4-A`/`P4-B`). |
| PERF-G03   | Verified    | The core-only release artifact passes the 15 MiB (15,728,640-byte) gate: current macOS build is 10,141,152 bytes (9.67 MiB) and Linux x86_64 build is 13,386,032 bytes (12.77 MiB) — verified via `scripts/verify_envelope.sh` and `scripts/profile_matrix.sh`. On Linux x86_64: `basic`/`fts` is 13,426,608 bytes (12.80 MiB), `vector` is 13,544,488 bytes (12.92 MiB), `slm` is 13,494,576 bytes (12.87 MiB), `team` is 14,009,192 bytes (13.36 MiB), `custom` is 14,474,440 bytes (13.80 MiB), and `extended` is 45,773,360 bytes (43.65 MiB). All feature builds verified under the 50 MiB budget. The `team`/`custom` figures here are 8-language builds; the archives that ship keep Cargo defaults on — see RELEASE-02. |
| PERF-G04   | Partial     | Unchanged incremental runs now avoid the staged copy entirely; changed-run publication still uses SQLite online backup plus atomic rename, so O(database) staging remains for real mutations and needs a different atomic delta design.                                                                                                                                                                                                                                                                                                                                                                                         |
| PERF-G05   | Closed      | Edge ingestion consumes `ProjectIndex::resolve_ids`, retaining interned `u32` endpoints instead of cloning source/target moniker strings, and `ProjectIndex` now uses an arena-backed `StringInterner` plus dense inline `first_candidate: Vec<u32>` (`crates/weave-graph-parse/src/resolve.rs`, 2026-11-16), bringing 500k-symbol full CLI indexing RSS down to **`57 MiB` on Linux** (`<= 80 MiB`). |
| PERF-G06   | Closed      | Persisted `nodes.semantic_key` preserves identity across span-only edits while distinguishing overload signatures; SQLite v7→v8 migration and backend regression tests pass.                                                                                                                                                                                                                                                                                                                                                                                                                                                    |
| PERF-G07   | Closed      | `CompactCsr` uses `u32` row offsets (`4 bytes/node`, down from `8 bytes/node` `usize`), `u32` column indices (`4 bytes/edge`), and a dense `index_to_id: Vec<NodeId>` (`4 bytes/node`), with reverse CSR constructed on demand and dropped after caller traversal. Verified at 500k symbols on Linux (`sqlite_mem_500k` `52 MiB`, 200-query MCP `weave_impact_radius` session `13 MiB`, `3 ms/query` avg). |
| PERF-G08   | Closed      | Parallel parsing now processes fixed `PARSE_CHUNK` batches, folds each batch serially in input order, and drops parsed results before admitting the next batch. The 65-file cross-batch order test passes, so no pending-result map can grow with repository size.                                                                                                                                                                                                                                                                                                                                                              |
| PERF-G09   | Closed      | SQLite FTS search now adaptively over-fetches and refills after visibility filtering at the storage boundary, stopping on index exhaustion or a bounded factor. `masked_heavy_ranking_still_fills_the_limit_with_visible_hits` and `search_filters_masked_hits_before_applying_the_limit` pass with masked top-ranked rows.                                                                                                                                                                                                                                                                                                     |
| PERF-G10   | Partial     | The binary-ANN/int8-rerank path has a repeatable mock-provider benchmark (`recall@10 = 0.300` on 2,000 chunks, `recall@10 = 0.980` at `10,000`–`100,000` chunks with `p50 = 13.0–130.1 ms` and `43.72 MiB` DB at 100k chunks on Linux, 2026-11-16), dimension guards, and a deterministic model-plus-dimension embedding fingerprint. A portable BGE provider and held-out code-quality result remain open; the measured mock recall must not be presented as BGE quality. |
| PERF-G11   | Partial     | Deterministic reciprocal-rank fusion of lexical and vector IDs is implemented with stable tie-breaking and unit coverage, and 1k–100k quantized-scan scale + 3-mode retriever comparison (`fts` `1.20 ms`, `vector` `3.50 ms`, `hybrid RRF` `4.71 ms`) are measured on Linux (2026-11-16). A held-out learned-model quality comparison remains open, so semantic relevance is still an optional experiment. |
| PERF-G12   | Verified    | Feature-isolation smoke coverage (`scripts/feature_isolation.sh`) passes all 14 optional features on the Linux VM (`2026-11-16`), and resource envelope verification (`scripts/verify_envelope.sh` + `scripts/pipeline_rss.sh`) passes core size (`12.77 MiB < 15 MiB`), feature builds (`<= 43.65 MiB < 50 MiB`), SQLite 500k RSS (`52 MiB <= 80 MiB`), Turso 500k RSS (`55 MiB <= 80 MiB`), full CLI 500k indexing RSS (`57 MiB <= 80 MiB`), and 500k MCP session RSS (`13 MiB <= 80 MiB`). |
| PERF-G13   | Closed      | Python test coverage verified on the Linux VM (`2026-11-16`): `cargo llvm-cov -p weave-graph-python --features python --lib --fail-under-lines 90` passes at **`96.72%` line coverage** (`95.65%` functions, 10/10 unit tests), and `maturin build --features python,extension-module` builds and passes CPython 3.12 wheel E2E verification. |
| AUTH-GH-01 | Closed      | Optional `github-auth` resolves `WEAVE_GITHUB_TOKEN` through GitHub `/user`, `/user/orgs`, and `/user/teams` with bounded retry, applies login, organization, and team role mappings, and uses Bearer authentication. A three-request local HTTP fixture verifies headers, identity parsing, org/team markers, and stable subject construction.                                                                                                                                                                                                                                                                                 |
| PERF-G14   | Closed      | Optional gzip negotiation is implemented for both MCP HTTP (`> 1,024 B`) and Hub snapshot downloads (size-checked: compressed payload used only when strictly smaller than raw). Crossover and payload ratios verified on the Linux VM (`2026-11-16`, `docs/impl.md` §4 `P4-G`): MCP JSON shrinks `4.08×`–`15.27×`, raw `.db` snapshots shrink `4.06×` (`144.90 KiB → 35.72 KiB`), and pre-compressed `.tar.zst` archives (`7,869 B → 7,892 B` gzip) automatically fall back to raw transfer with zero expansion. |
| RELEASE-01 | Closed      | **Closed in `v1.0.1`**: `.github/workflows/release.yml` built and published all 12 cross-platform archives (`weave` and `weave-custom` across `x86_64-unknown-linux-gnu`, `x86_64-unknown-linux-musl`, `aarch64-unknown-linux-musl`, `aarch64-apple-darwin`, `x86_64-apple-darwin`, and `x86_64-pc-windows-msvc`) plus `SHA256SUMS.txt` to GitHub Release `v1.0.1`. |
| PERF-G15   | Closed      | **Fixed 2026-11-16**: `crates/weave-graph-store-sqlite/src/vector.rs` (`search`) now accepts `visible: Option<&dyn Fn(&Node) -> bool>` directly. When `visible.is_some()`, stage 2 joins `FROM vec_chunks v JOIN nodes n ON n.id = v.rowid WHERE v.rowid IN (...)` in a single batch SQL query and filters before sorting/truncation; when `visible.is_none()`, stage 2 queries `vec_chunks` directly with zero `nodes` lookups. |
| PERF-G16   | Closed      | **Closed 2026-11-16 (`57 MiB <= 80 MiB` on Linux)**: Full CLI indexing of 500,000 symbols across 5,000 files originally peaked at `381 MiB` (`244 MiB` after removing duplicate `ProjectIndex`, `162 MiB` after pre-sizing via `node_count()`, `105–110 MiB` on macOS / `103 MiB` on Linux after the arena `StringInterner` and P1–P4 parallel pipeline). On 2026-11-16, profiling `ProjectIndex` isolated `by_short_name: HashMap<u32, Vec<u32>>` (`33.55 MiB` `HashMap` table + `500,000` individual `Vec<u32>` heap allocations = `~45 MiB`) as the remaining driver. Replacing `by_short_name` with a dedicated `short_names: StringInterner`, dense `first_candidate: Vec<u32>` (`2.0 MiB` at 500k symbols, storing single candidates inline via `std::slice::from_ref`), and collision-only `overflow: Vec<Vec<u32>>` (`crates/weave-graph-parse/src/resolve.rs`) cut peak RSS by `46 MiB` on Linux (`103 MiB → 57 MiB`). Verified on the Linux VM (`vmi3759337`) via `./scripts/pipeline_rss.sh`: `pipeline symbols=500000 files=5000 peak_rss_mib=57 budget_mib=80` and `mcp_session symbols=500000 queries=200 peak_rss_mib=13 total_wall_ms=698 avg_query_ms=3 budget_mib=80` (both pass with exit code `0`). |

Historical `v1.0.0` note: the initial `v1.0.0` workflow cancelled while two `x86_64-apple-darwin` legs were queued; `v1.0.1` subsequently verified and shipped the full 12-artifact matrix on GitHub Releases.

The Phase 4 work packages and acceptance criteria for these gaps are in
[impl.md](impl.md#4-phase-4-developer-performance-evidence-based-review--ci-gates).
The accepted profile/model boundaries are in [plan.md](plan.md).

## Phase 19 findings (2026-12-18)

Measured on this repository's own index and on the published `v1.0.1` archives; numbers and reproduction commands are in [performancev1.md](performancev1.md) §11 (baseline) and §12 (fix verification, 2026-12-19). Each row maps to a Phase 19 milestone in [impl.md](impl.md) §19.

| ID         | Status            | Issue and required closure |
| ---------- | ----------------- | -------------------------- |
| GRAPH-01   | **Closed**        | A Rust `use` from a sibling workspace crate (`use weave_graph_core::…`) is treated as external: the call is recorded as unresolved and gets no edge. `blast.rs` records `touched_by_ranges`, `Hunks` and `is_test_path` as unresolved; `Storage` accounts for 84 unresolved rows. Fixed: `crate_root_matches` (`resolve.rs`) recognizes a sibling crate's folder generically from any file path containing `/src/`. Closure met: `sibling_workspace_crate_import_resolves_not_external` asserts the `blast.rs` → `touched_by_ranges` edge exists (`resolve/tests.rs`); `unrelated_single_segment_import_still_blocked_as_external` guards a real external crate is still blocked. |
| GRAPH-02   | **Closed**        | Rust calls inside macro arguments (`format!`, `assert!`, `assert_eq!`, `vec!`) are never recorded. This is the root cause of both P18.14 misses and every P18.15 miss (replacing the earlier, wrong "same-file multi-caller" diagnosis). Fixed: `record_macro_token_calls` (`extract/rust.rs`), every macro, identifier-immediately-followed-by-token_tree. Closure met: P18.14 recall 4/6 → 6/6; P18.15 recall 3/9 → 7/9 (`performancev1.md` §12.3–§12.4). |
| GRAPH-03   | **Closed, narrower than planned** | The phantom check fails on names it cannot judge (2,526 findings on clean code, led by standard-library methods), and its message claims a "declared dependencies" check that does not exist — no manifest is read. Fixed: a 90-entry Rust std/prelude allowlist is excluded from findings outright (not reclassified to `incomplete`), and the message's false "declared dependencies" claim is removed. **Not done**, per-reference manifest matching: needs tracking which import produced each unresolved reference, which the current schema (bare name only) can't do — left for a future schema change, not fabricated here. Closure met on what was built: false positives 2,526 → 1,915, recall held at 6/6 (exceeds the 4/6 floor). |
| PERF-G17   | **Closed**        | Signatures are unbounded for nodes without a body: three JSON-key nodes from a committed `coverage.json` held 94.5% of all stored signature bytes (largest 3,090,578 characters). Fixed in two places, not one: `extract/util.rs`'s shared `signature`/`signature_by_body_kind` helper (grammar-based extractors) **and** the four query-VM data-file extractors (JSON, YAML, TOML, properties), which built their own unbounded first-line signature independently and are what the measured case actually went through — missed on first pass, found while verifying. Closure met: max stored signature `3,090,578` chars → `366` bytes on re-index; `query_vm_json_signature_is_capped_for_a_huge_minified_value` regression test added. |
| PERF-G18   | **Closed for this repository; large-repo before/after not measured** | The FTS `body` is the full source span and nested data keys re-index their subtrees: one 3 MB JSON file made the index 41.77 MiB instead of 6.55 MiB. Fixed: `body` is empty for JSON/YAML/TOML/properties nodes, capped at 4,000 chars otherwise. Closure met on this repository: `41.77 MiB → 7.01 MiB` (`-83%`) with the pathological file still physically present. **Not done**: a before/after on `kubernetes`/`torvalds/linux` would need a build from before the change; only absolute post-fix stage timings exist (`performancev1.md` §12.10): the `optional_ms` stage (docs, vector chunks, FTS text) is 34–76% of the index time of the shipped `weave` on six large repositories. |
| PERF-G19   | **Measured at scale; opt-in, default-on decision open** | A fresh full index has 19.9% free pages; `VACUUM` measured −21% (41.77 → 33.13 MiB). Built: `SqliteStorage::compact()`, wired into `full_reindex` behind `WEAVE_COMPACT_REBUILD=1` (off by default). Measured 2026-12-20 on six real repositories (`performancev1.md` §12.10, single runs on a shared VM): the database is 6.8–16.2% smaller (`linux` 1.78 → 1.49 GiB, `kubernetes` 1.23 → 1.14 GiB), compaction itself takes 4.0–32.6 s (3.4–5.1% of the uncompacted index time), node and edge counts are identical in all six, and peak RSS moved between −2.7% and +8.6% with no consistent direction. Open: turning it on by default is a product decision; a `compact()` failure (for example no temp space for `VACUUM`'s copy) currently aborts the whole rebuild and would need to degrade to a warning. |
| REPO-01    | **Closed**        | Generated `coverage.json` (3,090,728 B, commit `c1b6101`) is tracked on `main`, `develop` and `release/v1.0.1`. Fixed: `git rm --cached`, added to `.gitignore`; history unchanged, as planned. |
| GRAPH-04   | **Closed** (found verifying P19.2, not in the original P19 plan) | Rust's extractor never indexes a top-level `const` item as a symbol at all. Found live: the one P18.15 mutation that mutates `const SUMMARY_CHARS` still predicts 0 candidates after P19.2, even though `weave query "callers(summary)"` confirms the call graph itself correctly lists both real callers — `weave_working_tree_impact`'s "innermost symbol overlapping the hunk" step has no symbol to find for a hunk that touches only an unindexed `const`. Fixed 2026-12-20: `const_item` and `static_item` (both are items, at module scope or inside an `impl`) are indexed as `SymbolKind::Constant` (`"constant"`, `extract/rust.rs`); test `top_level_const_and_static_are_indexed_as_constant_symbols`. P18.15 re-run: 9/9 (1.00), up from 7/9, with the `SUMMARY_CHARS` row now matched 2/2. Only Rust was checked — other extractors' handling of top-level constants was not audited. |
| GRAPH-05   | **Open, new** (found closing GRAPH-04, 2026-12-20) | The Rust extractor indexes only `struct`, `function` (free and `impl`-scoped), `const` and `static` items. A probe file with an `enum`, a `trait`, a `type` alias, a `union` and a `macro_rules!` indexed as just its `struct` and `function`: the others get no symbol, so a hunk that touches only one has nothing to match in `weave_working_tree_impact`/`weave blast`, the same gap GRAPH-04 had for `const`. Not fixed: new symbols change node counts, exported-contract hashes (`federation`) and the index-footprint figures, so it needs its own before/after. Closure: index these item kinds, re-run P18.15 and the footprint measurements. |
| ROBUST-01  | **Closed**        | `weave index` aborted the whole process (`thread '<unknown>' has overflowed its stack`, SIGABRT) on source nested a few thousand levels deep (Rust aborts somewhere between 1,000 and 2,000): `rust-lang/rust` (`tests/ui/parser/survive-peano-lesson-queue.rs`, 8.1 MB of generated code whose own header sets `RUST_MIN_STACK=33554432` for rustc) and `llvm/llvm-project` both crashed the shipped `weave` partway through (29.5 s and ~80 s in). Synthetic reproduction, `S(S(…Z…))` as one expression: Rust 1,000 deep passes and 2,000 aborts; JavaScript, Python, Go and Java 1,000 pass and 5,000 abort. Cause: every extractor recurses once per AST level, on a parser-pool worker with the default 2 MiB stack. Fixed: the pool and every command's thread run with a 256 MiB stack (`EXTRACT_STACK_BYTES`), falling back to default stacks if the host refuses; regression test `parser_pool_survives_a_deeply_nested_source_file` aborts without the change and passes with it, and both repositories now index to completion. Limit: bounded by the stack, not unbounded — a source nested far deeper than 20,000 levels is untested, and the `llvm` trigger file was not identified (same error text, fixed by the same change). |
| RELEASE-02 | Open (P19.8), docs half done | Release archives are built with Cargo defaults on, so shipped `v1.0.1` binaries are 44.51 MiB (`weave`) / 44.95 MiB (`weave-custom`) unpacked — inside the 50 MiB extended target but ungated (CI gates only `core`). Done 2026-12-20: the size claims in `README.md`, `getting-started.md`, `features.md` and `plan.md` §2.2 now name their artifact (published vs `--no-default-features`), and the docs describe two release tiers only. `team`/`custom` gained default features after `v1.0.1` (`viz`/`watch`; `custom` also `framework-routes`), moving the `--no-default-features` sizes to 13.63 / 14.08 MiB on the branch; the published sizes barely moved. Still open: a CI gate on the release configurations, re-measuring at the next tag, and the same correction in any doc not yet found. |
| PERF-G20   | Open (P19.14)     | The synthetic 500k gate passes at 57 MiB, but `kubernetes` (211,159 symbols) peaks at 209.4 MiB indexing and 111.6 MiB in MCP. Closure: profile, then either a real-corpus gate or a restated Core Invariant 4 scope (product decision). |
| PERF-G21   | Open (P19.15)     | `weave query callers` on `torvalds/linux` takes 31.36 s against 9.00 s for `callees`; unexplained. Closure: profiling result recorded before any fix. |

## Documentation interoperability verification

| ID         | Status                    | Issue and required closure                                                                                                                                                                                                                   |
| ---------- | ------------------------- | -------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| DOC-OBS-01 | Closed, manually verified | JSON Canvas export is covered by a passing schema check, and a fresh CLI-generated canvas has valid `nodes`/`edges` arrays with unique IDs. A three-card, two-edge sample canvas was opened and visually verified in Obsidian on 2026-09-14. |

## Security, storage and Phase 3 capability register

The original Phase 3 audit used some inaccurate product-tier claims as its
starting point. The statuses below follow its later per-issue corrections
plus a subsequent security review. A feature gap is not automatically
a vulnerability. Before prioritizing a deferred row, re-check source and the
deployment threat model.

| Original ID | Status                       | Current interpretation / next action                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                           |
| ----------- | ---------------------------- | ------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------ |
| CORE-01     | Open, scope clarified        | `TursoStorage` is implemented and tested as a library-only backend (15 tests pass, 500k indexing at 19 MiB RSS verified via `crates/weave-graph-store-turso/examples/mem_500k.rs`). It is NOT available in any CLI build — not in `weave` (default), not in `weave-custom` (`--features custom`). The `weave-graph-cli` crate has no `turso` feature and does not depend on `weave-graph-store-turso`. External Rust code can use `TursoStorage` directly via the `weave-graph-store-turso` crate. A CLI backend selector requires a separate binary or build-matrix decision. |
| CORE-02     | Closed                       | Search methods were added to the `Storage` trait; this does **not** resolve CORE-01.                                                                                                                                                                                                                                                                                                                                                                                                                                                                                           |
| CORE-03     | Closed                       | Optional MCP semantic and policy tools were registered and feature forwarding through the CLI was fixed.                                                                                                                                                                                                                                                                                                                                                                                                                                                                       |
| SEC-01      | Closed, caveat               | Vector visibility is applied before final rerank truncation. Continue to test top-k behavior and timing/metadata exposure under realistic RBAC policies.                                                                                                                                                                                                                                                                                                                                                                                                                       |
| SEC-02      | Closed for export path       | Later review fixed vector-row purge and fail-closed sanitized Hub snapshots. Shared local vector-store visibility and retention policy remain deployment decisions, not proof of an active leak.                                                                                                                                                                                                                                                                                                                                                                               |
| SEC-03      | Closed                       | Vector search is exposed through the `Storage` trait and guarded call boundary.                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                |
| SEC-04      | Closed                       | MCP semantic-search tool was wired with feature forwarding and masking tests. Its mock embedding is not production semantic retrieval.                                                                                                                                                                                                                                                                                                                                                                                                                                         |
| SEC-05      | Closed for opt-in policy     | `--require-as` / `[rbac] require_identity` gate MCP startup. Do not silently impose RBAC on unconfigured solo repos; verify each future transport's identity path.                                                                                                                                                                                                                                                                                                                                                                                                             |
| SEC-06      | Closed for configured grants | Anonymous waivers are denied when the repo grants `allow-drift` to configured users.                                                                                                                                                                                                                                                                                                                                                                                                                                                                                           |
| SEC-07      | Closed                       | HTTP bearer identity is checked before body read, and stdio now accepts per-request `_meta.token` credentials through the same transient handler path. Added regression coverage proving a valid stdio token resolves an identity and is not reflected in output; invalid/missing credentials remain fail-closed when `require_auth` is enabled.                                                                                                                                                                                                                               |
| IDP-01      | Closed                       | RFC 7643 object-array `roles` and `groups` are ingested, with regression coverage for both flat and object-array payloads. Group values are preserved as `group:<value>` markers for policy mapping.                                                                                                                                                                                                                                                                                                                                                                           |
| IDP-02      | Closed, opt-in               | Loopback SCIM can enforce a configured bearer token; an unset token retains the earlier local unauthenticated mode.                                                                                                                                                                                                                                                                                                                                                                                                                                                            |
| RBAC-01     | Deferred capability          | Path-scoped roles need an approved role-model expansion and authorization tests.                                                                                                                                                                                                                                                                                                                                                                                                                                                                                               |
| RBAC-02     | Closed                       | `[rbac.group_mappings]` maps SCIM `group:<value>` markers to Weave roles during guard construction. Direct roles are preserved, mapped roles are deduplicated, malformed mappings are ignored, and focused RBAC tests cover ingestion plus authorization.                                                                                                                                                                                                                                                                                                                      |
| POL-01      | Closed, staged validation    | CLI policy lint now fails closed whenever an RBAC guard hides nodes or edges, even without `--fail-on-masked`; the MCP policy tool returns an error for the same incomplete view. Focused regressions are present, but the currently hanging Rust test executables must be resolved before release closure.                                                                                                                                                                                                                                                                    |
| POL-02      | Deferred capability          | Semantic-coupling policy checks are not implemented; require a quality and false-positive evaluation before gating CI.                                                                                                                                                                                                                                                                                                                                                                                                                                                         |
| POL-03      | Closed                       | Mask-induced orphan reports are annotated, using one graph fetch for both views.                                                                                                                                                                                                                                                                                                                                                                                                                                                                                               |
| POL-04      | Deferred capability          | Role/team ownership and boundary exemptions need an approved policy schema.                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                    |
| POL-05      | Deferred capability          | Waiver role hierarchy and bypass audit trail require a policy decision; do not rely on the obsolete `WEAVE_ALLOW_DRIFT` claim.                                                                                                                                                                                                                                                                                                                                                                                                                                                 |
| FED-01      | Deferred capability          | Cross-repository boundary linting is not yet a local federation capability.                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                    |
| PROV-01     | Closed, shared-secret scope  | Live registry wiring now uses domain-separated HMAC-SHA-256 with a secret read from `--provenance-key-file`; `weave sync push --provenance-key-file` can sign locally. Both reject secrets shorter than 32 bytes, and the inline secret flag was removed to avoid process-list exposure. This provides integrity and shared-secret possession, not public-key PKI, non-repudiation, or a Merkle tree.                                                                                                                                                                          |
| HUB-01      | Closed, opt-in               | Hub canvas accepts an injected `CanvasAuthorizer` and applies repository and module filtering before serialization on both single-repository and mesh routes. Real TCP tests verify denied repositories/modules are absent; deployments must explicitly bind the authorizer with Hub bearer authentication for per-identity policy.                                                                                                                                                                                                                                            |
| HUB-02      | Closed, fail-closed remotely | Hub bearer authentication remains optional on loopback, but argument validation rejects every non-loopback bind without a non-empty token. Remote MCP HTTP similarly requires an RBAC build plus configured per-request bearer tokens and rejects a fixed `--as` identity.                                                                                                                                                                                                                                                                                                     |
| HUB-03      | Deferred capability          | Central mesh policy endpoint depends on an approved FED-01 design.                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                             |

## Closed historical resource findings

These identifiers remain here so older review notes can be traced, but their
original "resolved" labels do **not** prove the present 80 MB/latency envelope.

| Original ID | Recorded resolution or disposition                                                                                                                                                                                                                                                             |
| ----------- | ---------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| PERF-01     | Hub worker timeout/pruning and later concurrency/admission limits.                                                                                                                                                                                                                             |
| PERF-02     | WAL checkpoint and staged-swap handling.                                                                                                                                                                                                                                                       |
| PERF-03     | Registry mutex poisoning handling.                                                                                                                                                                                                                                                             |
| PERF-04     | Missing-symbol query error rather than unchecked panic.                                                                                                                                                                                                                                        |
| PERF-05     | Iterative Tarjan SCC for the federation path.                                                                                                                                                                                                                                                  |
| PERF-06     | Chunked parse/write path; PERF-G08 and PERF-G01 remain.                                                                                                                                                                                                                                        |
| PERF-07     | Python binding lock errors converted to Python errors.                                                                                                                                                                                                                                         |
| SCALE-01    | Git-aware discovery was recorded; historical sub-350ms claim was not reproduced here and must not be published as current.                                                                                                                                                                     |
| SCALE-02    | Git sentinel watcher was recorded; million-file behavior has no pinned gate here.                                                                                                                                                                                                              |
| SCALE-03    | Binary/int8 vector compression exists as groundwork; this does not close PERF-G10/G11 or prove ANN.                                                                                                                                                                                            |
| SCALE-04    | Roaring-based graph work was recorded; historical microsecond claim needs a pinned benchmark.                                                                                                                                                                                                  |
| SCALE-05    | CI cache restore/publish strategy was recorded; external quota assumptions require re-checking.                                                                                                                                                                                                |
| CSR-M3.9    | The earlier CSR bytes-per-node formula was corrected, unused `f64` weights were removed, and reverse CSR became lazy/temporary. The 500k **full pipeline** memory gate remains PERF-G01, kept separate from this per-structure CSR measurement. |

## Documentation accuracy issues

- The plan and older reviews use "default build" inconsistently. The core size
  target applies to `--no-default-features`; Cargo defaults include extended
  languages. Every size claim must name the artifact and bytes. Release
  archives keep those defaults on, so they ship the extended languages
  (RELEASE-02).
- Older plans describe a hybrid/ANN/learned semantic pipeline as shipped.
  The mock provider and quantized scan are groundwork; production semantic
  quality and ANN evidence are PERF-G10/G11.
- Older issue and feature matrices contain unsupported flags, role semantics,
  platform assurances and synthetic timings. Treat examples as design
  sketches until checked against the CLI/configuration and measured artifacts.
- Product/release notes must not claim a published `v1.0.0` release until a
  release artifact exists. See RELEASE-01.

## Historical Phase 3 per-issue rationale

The following detailed findings are preserved from the 2026-09-13 audit so
the threat model and rejected remediations are not lost. Its embedded
"Fixed"/"Verified" notes describe that audit's time, and some baseline
feature-matrix claims were later corrected. The registry above, plus the
later security and performance review, takes precedence for current status.
Do not implement a proposed flag or backend enum solely from this appendix.

### 2. Core Feature & Dual-Tier Storage Gaps (CORE-01 to CORE-03)

#### CORE-01: Concrete `SqliteStorage` Coupling in CLI and MCP Server

- **⚠️ Investigated, still open (2026-09-13) — the original remediation is unsafe to build as written**: this pass set out to implement exactly the remediation below (a `StorageBackend` enum + `Deref<Target = dyn Storage>`) as part of Phase 3. Before wiring it into `open_storage_for_read`/`McpHandler`, a cross-compat check was run: open a `SqliteStorage` connection, then open a `TursoStorage` connection in the _same process_. It panics — an isolated cross-compatibility test opening `TursoStorage` after `SqliteStorage` in the same process reproduces it every time, on unrelated files, even fully in-memory. Root cause: `weave-graph-store-sqlite` (`rusqlite`, feature `bundled`) and `weave-graph-store-turso` (`libsql`, feature `core`) each statically link their **own vendored `sqlite3.c`**. The two bundled libraries' symbols collide at link time (`ld: duplicate symbol '_sqlite3_prepare_v2'` and dozens more — macOS `ld` tolerates this with a warning, silently picking one), and at runtime the second library to actually open a connection hits libsql's own threading-configuration self-check and panics: `"libsql was configured with an incorrect threading configuration"`. This is not a config problem on one machine — it is data about how the two crates' native dependencies are built, confirmed by an isolated experiment before assuming it was a fluke. Because `weave-graph-cli`'s indexing/write path calls `SqliteStorage::open` unconditionally (never gated by `turso`), **any single `weave` binary that also links `weave-graph-store-turso` carries this landmine** — not a corner case, a guaranteed panic the moment any code path in that one process opens both. Shipping the `StorageBackend`/`Deref` wiring as originally described would compile clean, pass review, and then crash the first time an operator actually flips `storage.backend = turso` on. Moved to §9 Phase 4 as a decision item (needs a build-matrix choice, not just code) rather than left as ready-to-build Phase 3 w...
- **Location**: [`crates/weave-graph-cli/src/main.rs:L1272-1291`](../crates/weave-graph-cli/src/main.rs#L1272-L1291), [`crates/weave-graph-mcp/src/handler.rs:L64-85`](../crates/weave-graph-mcp/src/handler.rs#L64-L85), and [`crates/weave-graph-store-turso/Cargo.toml`](../crates/weave-graph-store-turso/Cargo.toml)
- **Root Cause**:
  The product design specifies that both Standard and Self-Hosted tiers support either SQLite WAL or Turso libSQL storage. However, `open_storage_for_read` in CLI and `McpHandler` in MCP server hardcode concrete `SqliteStorage` initialization (`Result<(SqliteStorage, PathBuf), ...>` and `RefCell<SqliteStorage>`). Neither uses the `Box<dyn Storage>` trait or a `StorageBackend` dynamic dispatcher, rendering `--features turso` completely inoperative at runtime.
- **Dual-Tier Impact**:
  - `crates/weave-graph-store-turso` implements the `Storage` trait for embedded libSQL. `weave-graph-cli/Cargo.toml` does NOT have a `turso` feature — `weave-graph-store-turso` is not a dependency of the CLI crate at all. Turso is library-only, available only to external Rust code that depends on `weave-graph-store-turso` directly.
  - However, enabling the `turso` feature in either Standard or Self-Hosted tier produces no operational effect because the CLI and MCP handlers can only construct `SqliteStorage` — and, per the finding above, cannot safely be made to construct `TursoStorage` either without a build-matrix change, since the two backends can never coexist in one linked binary.
- **Remediation**:
  - ~~Introduce a unified `enum StorageBackend { Sqlite(SqliteStorage), #[cfg(feature = "turso")] Turso(TursoStorage) }` implementing `Deref<Target = dyn Storage>`.~~ Superseded — see §9 Phase 4 item 10 for the corrected options (separate binary vs. documenting the limitation).
  - **Feasibility (2026-09-13) — corrected**: the `Deref<Target = dyn Storage>` mechanics themselves are indeed trivial (confirmed: `CORE-02`/`SEC-03`'s trait-level change this pass already makes every downstream read command `&dyn Storage`-generic, so an enum wrapper would need zero further call-site changes). What's _not_ mechanical, and not a matter of effort, is that the enum's two variants can never both be exercised in one process. This was the one piece the original feasibility note didn't check before calling it "medium effort, no architectural blocker."

---

## Claims removed from user-facing product documentation

The following claims were removed or narrowed in `docs/product/*.md` during
the documentation audit. They remain listed here so their absence is not
mistaken for implementation or release approval.

| Removed claim                                                                                         | Reason it was removed                                                                                                                                                                                                          | Tracking                               |
| ----------------------------------------------------------------------------------------------------- | ------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------ | -------------------------------------- |
| The default build is below 15 MB and the full indexing process stays below 80 MB RAM at 500k symbols. | The small target applies only to the explicit `--no-default-features` artifact; whole-pipeline RSS has no repeatable CI gate.                                                                                                  | PERF-G01, PERF-G03, PERF-G12           |
| Vector search is production semantic search, binary ANN, or a measured hybrid BM25/vector system.     | Deterministic hybrid rank fusion and a mock ANN benchmark now exist, but BGE quality, quantization loss, and production acceptance thresholds remain unverified.                                                               | PERF-G10, PERF-G11                     |
| BGE or another learned embedding model is bundled, portable, or quality-certified.                    | A real provider, installer, complete fingerprint, and Intel/macOS portability evidence are still open.                                                                                                                         | PERF-G10                               |
| SLMs provide measured accuracy/TTFT, ADR extraction, autonomous refactoring, or zero-RSS guarantees.  | Model artifacts and end-to-end evaluation are not part of the verified release surface.                                                                                                                                        | PERF-G10; Phase 4 P4-E                 |
| Weave provides built-in SSO/OIDC/SAML integrations or vendor-specific IdP adapters.                   | Generic SCIM, group mappings, and the optional GitHub token identity adapter are available. Generic OAuth/OIDC authorization-code flow, SAML, and interactive SSO remain unimplemented.                                        | IDP-01, RBAC-02                        |
| Provenance is built-in Merkle/PKI/non-repudiation protection.                                         | Core operation is standalone and provenance is optional. The opt-in registry path uses an operator-supplied shared secret and provides integrity checking only; production Merkle/PKI requires a deployment-supplied provider. | PROV-01                                |
| Turso is a selectable backend of the normal `weave` CLI.                                              | `TursoStorage` is library-only today; no CLI selector or supported Turso distribution exists.                                                                                                                                  | CORE-01                                |
| Hub provides authenticated, per-identity RBAC diagrams or a centralized mesh policy endpoint.         | Opt-in bearer authentication and injected per-identity canvas filtering are available; cross-repository policy linting is not implemented.                                                                                     | HUB-01, HUB-02, HUB-03, FED-01         |
| Universal sub-millisecond latency, 92% token reduction, or cross-platform certification.              | These were projections or environment-specific observations without reproducible release gates for every supported profile/platform.                                                                                           | PERF-G02, PERF-G03, PERF-G12, PERF-G13 |

The canonical user-facing rule is: document only interfaces verified in the
current tree, and describe optional semantic, SLM, Turso, Hub, and enterprise
features with their explicit opt-in and deployment limitations. Detailed
acceptance work remains in [impl.md](impl.md); the table above is this
document's own deferred-claim inventory.

#### CORE-02: Search & Vector Methods Bypassing `Storage` Trait Interface

- **✅ Fixed (2026-09-13)**: `search_symbols`/`search_vector` moved from inherent `SqliteStorage` methods to `impl Storage for SqliteStorage` overrides; the trait itself now declares both with a default "unsupported" body (mirroring `upsert_trace_span`'s existing shape), so `TursoStorage` and any future backend compile with zero stub work. See §9 Phase 3 row 6 for the full change list and tests. (Note: this does _not_ mean `TursoStorage` can safely coexist with `SqliteStorage` in one process — see CORE-01's own section for that separate, unresolved finding. This trait declaration is real and useful independent of that: it also gives `weave-graph-mcp`'s new `weave_search_semantic` tool — §9 Phase 3 row 7 — a way to call `search_vector` through `&dyn Storage` without ever needing a concrete `SqliteStorage` type.)
- **✅ Verified (2026-09-13)**: confirmed — `search_symbols` (`backend.rs:217`) and `search_vector` (`backend.rs:240`) are `pub fn` inherent methods on `SqliteStorage`, not declared anywhere on the `Storage` trait (`weave-graph-core/src/storage.rs:10`). Real gap.
- **Location**: [`crates/weave-graph-core/src/storage.rs`](../crates/weave-graph-core/src/storage.rs) vs [`crates/weave-graph-store-sqlite/src/backend.rs`](../crates/weave-graph-store-sqlite/src/backend.rs)
- **Root Cause**:
  The product design defines Symbol Search (BM25) and Semantic Search (1-bit ANN + int8 rescore) as core search capabilities. However, `search_symbols` (FTS5) and `search_vector` (`vec0`) are defined solely as inherent methods on `SqliteStorage` rather than on the `Storage` trait. As a result, non-SQLite backends (such as `TursoStorage`) cannot fulfill search queries through the storage abstraction.
- **Dual-Tier Impact**:
  - `TursoStorage` cannot support `weave search` or `weave search --semantic` even though libSQL supports full-text search and vector extensions.
  - Test mocks and alternative backends cannot exercise search capabilities.
- **Remediation**:
  - Declare optional `search_symbols` and `search_vector` methods on the `Storage` trait with default "unsupported" error returns.
  - **Feasibility (2026-09-13)**: real and low-risk. `weave-graph-core` already carries `fts`/`vector` Cargo features (used elsewhere in the workspace's feature graph), so gating the new trait methods behind the same features costs nothing new. A default `fn search_symbols(&self, ...) -> Result<_, StorageError> { Err(StorageError::Backend("not supported by this backend".into())) }`-style method needs no new `StorageError` variant at all — `Backend(String)` (`weave-graph-core/src/error.rs`) already fits. Small, additive change. Low effort, no blocker — this is the prerequisite CORE-01's `StorageBackend` enum needs before Turso can answer `weave search` at all.

---

#### CORE-03: MCP Tool Surface Parity Gap Between Standard and Self-Hosted Tiers

- **✅ Fixed (2026-09-13)**: `McpHandler::handle_tools_list`/`handle_tools_call` now register `weave_search_semantic` (feature `vector`) and `weave_policy_lint` (feature `policy-lint`), following the exact `#[cfg(feature = "notes")]` pattern the existing `weave_pin_note`/`weave_recall_notes` pair already used. See §9 Phase 3 row 7 for the full change list and tests.
- **✅ Verified (2026-09-13)**: confirmed — `McpHandler::handle_tools_list` (`crates/weave-graph-mcp/src/handler.rs`) hardcodes exactly 4 tools (6 with `notes`); no `weave_search_semantic` or `weave_policy_lint` tool exists at all, `vector`/`policy-lint` features or not. Real gap. Note the original "Self-Hosted Tier bundles vector/policy" framing this was raised under is itself imprecise (those are independent Cargo features available in any tier, not exclusive to a "Self-Hosted Tier" as a monolithic switch) — but the underlying MCP tool-surface gap is real regardless of that framing.
- **Location**: [`crates/weave-graph-mcp/src/tools.rs`](../crates/weave-graph-mcp/src/tools.rs) & [`crates/weave-graph-mcp/src/handler.rs`](../crates/weave-graph-mcp/src/handler.rs)
- **Root Cause**:
  The product design notes that while Standard Tier exposes 4 baseline tools, Self-Hosted Tier (`weave-custom`) bundles vector and policy linting. However, `McpHandler::list_tools` statically returns only 4 tools (`repo_map`, `file_api`, `trace_calls`, `impact_radius`), lacking conditional compile-time registration (`#[cfg(feature = "vector")]`, `#[cfg(feature = "policy-lint")]`) to expose `weave_search_semantic` and `weave_policy_lint`.
- **Dual-Tier Impact**:
  - When running in Self-Hosted Tier (`weave-custom`), AI agents connected via MCP cannot call `weave_search_semantic` or `weave_policy_lint` even though the binary contains vector and policy engines.
- **Remediation**:
  - Dynamically register `weave_search_semantic` (under `feature = "vector"`) and `weave_policy_lint` (under `feature = "policy-lint"`) in `McpHandler::list_tools`.
  - **Feasibility (2026-09-13)**: real, and the pattern to copy already exists in the same file — `weave_pin_note`/`weave_recall_notes` are already conditionally pushed into the tool list under `#[cfg(feature = "notes")]`. Adding two more tools the same way is mechanical. Two real prerequisites, not blockers but sequencing to note: `weave_search_semantic` should land after SEC-01's masking-order fix (otherwise it just adds a new caller to the same starvation bug), and `weave_policy_lint` needs `weave-graph-mcp` to gain a `policy-lint` Cargo feature and a dependency on `weave_graph_core::policy` (currently absent from that crate's `Cargo.toml`).

---

### 3. Vector & RBAC Interactions (SEC-01 to SEC-04)

#### SEC-01: Post-Query Filtering in Semantic Search (Top-$K$ Starvation & Metadata Leak)

- **✅ Fixed (2026-09-13)**: `vector::search` now filters stage-2 reranked candidates by an optional visibility predicate before `truncate(limit)`, not after — see §9 Phase 2 row 5 for the full change list and tests.
- **✅ Verified (2026-09-13)**: confirmed — `run_semantic` (`search.rs:74-90`) calls `storage.search_vector(&embedder, query, limit, OVERSAMPLE)` (`OVERSAMPLE = 4`, `search.rs:71`) and then filters the returned set through `visible` (`search.rs:86`) _after_ retrieval already truncated to `limit` candidates. Masked hits are dropped, never backfilled from beyond the oversample window. Real gap, accurately described.
- **Location**: [`crates/weave-graph-cli/src/search.rs`](../crates/weave-graph-cli/src/search.rs) (`run_semantic`)
- **Root Cause**:
  The product design specifies a 3-stage funnel (1-bit ANN oversample -> int8 rescore -> `RbacGuard` visibility filter). In `search.rs`, `storage.search_vector(&embedder, query, limit, OVERSAMPLE)` performs candidate retrieval unconditionally on the global `vec_chunks` table, returning the top `limit` raw `NodeId`s. The post-query loop filters nodes _after_ truncation:
  ```rust
  if visible.is_none_or(|v| v(&node)) {
      nodes.push(node);
  }
  ```
- **Invariant & Security Impact**:
  1. **Top-$K$ Starvation**: If the top $K$ most relevant code chunks belong to internal/restricted files (e.g., `src/payment/secret.rs`), the post-filter discards them all and returns **0 results**, even if visible public symbols exist at ranks $K+1 \dots 2K$.
  2. **Metadata Side-Channel**: An unprivileged user can probe the index with targeted keywords and infer the existence of confidential internal files by detecting unexpected result-count drops or score gaps.
- **Remediation**:
  - Oversample candidate generation in proportion to masked density, or pass an RBAC node-id visibility bitmask into the Stage 2 int8 rescore before truncating to `limit`.
  - **Feasibility (2026-09-13)**: the second option is genuinely the easier one, and more feasible than it first looks. Per `impl.md` M3.7's own build notes, `vec0`'s KNN planner already can't combine a literal `LIMIT` with an `AND rowid IN (...)` filter (a real `sqlite-vec` limitation hit during that milestone), which is _why_ Stage 2 (int8 rerank) was already restructured into a plain, non-KNN Rust-side row read and score — not a SQL-level filter. That means a visibility predicate is trivial to thread in: filter candidate rows in that existing Rust loop before taking the top `limit`, no new SQL query shape needed. "Oversample in proportion to masked density" is the harder option (requires estimating density, which nothing currently tracks) and isn't necessary once the simpler fix is in. Low-medium effort, no blocker.

---

#### SEC-02: Unrestricted Code Chunk Embeddings in Shared Database Snapshots

- **✅ Verified (2026-09-13)**: no `[vector.exclude]` (or any per-path exclusion) config exists anywhere in `crates/weave-graph-cli/src/config.rs` or its callers — confirmed by the same `config::get_key` call-site audit done for `docs/product/configuration.md` this session. Real gap: `weave sync push` ships the whole `graph.db` including `vec_chunks`, unconditionally.
- **Location**: [`crates/weave-graph-cli/src/index.rs`](../crates/weave-graph-cli/src/index.rs) (`build_vector_chunks`) & [`crates/weave-graph-store-sqlite/src/vector.rs`](../crates/weave-graph-store-sqlite/src/vector.rs)
- **Root Cause**:
  The product design details that `weave index` populates `vec_chunks` and `weave sync push` distributes `.tar.zst` snapshots to Hub. `build_vector_chunks` slices raw source spans for all symbols across the entire repository and stores quantized embeddings in `vec_chunks` without checking `[vector.exclude]` or RBAC visibility rules, embedding proprietary text into shared database artifacts.
- **Invariant & Security Impact**:
  - While node metadata (symbols, paths, line numbers) is masked at query time via `RbacGuard`, the underlying `vec_chunks` table contains mathematical representations of proprietary/private source text.
  - If a snapshot of `.weave/graph.db` is shared across network shares, Turso replicas, or external developers, quantized vectors are susceptible to dictionary attacks and distance probing.
- **Remediation**:
  - Support `[vector.exclude]` path globs in `.weave/config.toml` to prevent embedding private modules.
  - **Feasibility (2026-09-13)**: real and additive — `build_vector_chunks` (`index.rs`) already iterates per-node source spans before embedding, so a path-glob check gates cleanly at that one call site (needs a small glob-matching helper; this workspace has no glob dependency yet, so either add one — `glob`/`globset` — or reuse the existing prefix-matching style `weave_graph_core::policy::in_module` already uses for boundary rules, which may be good enough without full glob syntax). The second half of the remediation ("purge `vec_chunks` rows for non-public paths when exporting/serving shared snapshots") is the harder, separate half: `weave sync push` ships the whole `graph.db` file as-is (no export-time filtering exists anywhere in `sync.rs` today), so this needs new logic, not a toggle on existing filtering. Medium effort overall; the exclude-glob half is low effort, the snapshot-purge half is real new work.
  - When exporting or serving shared snapshots, purge or skip `vec_chunks` rows belonging to non-public paths.

---

#### SEC-03: Storage Trait Abstraction Omission for Vector Search

- **✅ Fixed (2026-09-13)**: landed together with CORE-02 (same change). `search_vector`'s new trait signature takes `Option<&dyn Fn(&Node) -> bool>` for `visible`, exactly as this issue's own feasibility note recommended — not `Identity`, so `weave-graph-core`'s `vector` feature still carries no dependency on its `rbac` feature. See §9 Phase 3 row 6.
- **✅ Verified (2026-09-13)**: same underlying fact as CORE-02 (`search_vector`/`rebuild_vector_index` are inherent `SqliteStorage` methods) — real gap, correctly cross-referenced from a different angle (masking-abstraction consistency rather than backend portability).
- **Location**: [`crates/weave-graph-core/src/storage.rs`](../crates/weave-graph-core/src/storage.rs) vs [`crates/weave-graph-store-sqlite/src/backend.rs`](../crates/weave-graph-store-sqlite/src/backend.rs)
- **Root Cause**:
  The product design requires that storage and query masking remain unified across backends. However, `search_vector` and `rebuild_vector_index` are implemented as inherent methods on `SqliteStorage`, bypassing the backend-agnostic `Storage` trait and preventing pluggable backends (such as Turso) from implementing vector search.
- **Invariant & Architectural Impact**:
  - Violates **Core Invariant 7** (RBAC must live at the storage/query layer) and crate decoupling.
  - Alternative storage backends (e.g. Turso / libSQL) cannot implement vector search uniformly, preventing pluggable vector storage implementations.
- **Remediation**:
  - Extend the `Storage` trait with optional feature-gated vector methods that accept `Identity` or visibility predicates.
  - **Feasibility (2026-09-13)**: same underlying change as CORE-02's remediation — do them together, not twice. Note `Identity` itself lives behind the `rbac` feature in `weave-graph-core`, while `search_vector` lives behind `vector` — a trait method signature that references `Identity` directly would force `vector` to depend on `rbac` being compiled too, which isn't true today (you can have `vector` without `rbac`). Passing a plain `Option<&dyn Fn(&Node) -> bool>` visibility predicate (the same shape every other masked call site in this codebase already uses) avoids that coupling — prefer that over threading `Identity` into the trait itself.

---

#### SEC-04: MCP Server Omission of Vector Search Tool

- **✅ Fixed (2026-09-13)**: landed together with CORE-03 (same change). `weave_search_semantic` (`crates/weave-graph-mcp/src/search_semantic.rs`) is wrapped with the session's bound `RbacGuard` exactly as this issue's remediation asked — same `self.rbac_guard.as_ref().map(|g| move |n: &Node| g.visible(n))` pattern every other masked tool in this handler already uses, and it lands _after_ SEC-01's pre-truncation fix (Phase 2), so it never shipped the Top-K starvation bug. See §9 Phase 3 row 7.
- **✅ Verified (2026-09-13)**: same underlying fact as CORE-03, restated for the vector-specific case. Real gap.
- **Location**: [`crates/weave-graph-mcp/src/tools.rs`](../crates/weave-graph-mcp/src/tools.rs) & [`crates/weave-graph-mcp/src/handler.rs`](../crates/weave-graph-mcp/src/handler.rs)
- **Root Cause**:
  The product design defines Semantic Search as an accessible intelligence capability. However, `crates/weave-graph-mcp` does not declare a `weave_search_semantic` tool schema or dispatch handler in `McpHandler::call_tool`, leaving AI agents unable to trigger vector search over MCP even when the binary is compiled with `--features vector`.
- **Impact**:
  - LLM agents interacting via MCP are limited to exact-match or graph-walking tools, unable to leverage semantic code discovery.
- **Remediation**:
  - Add `weave_search_semantic` to MCP tool handlers under `#[cfg(feature = "vector")]`, ensuring it is wrapped with the session's `RbacGuard`.
  - **Feasibility (2026-09-13)**: same remediation as CORE-03's tool-registration half; see that note. Do CORE-03 and SEC-04 as one change, not two.

---

### 4. CLI Permission Execution & Identity Gaps (SEC-05 to SEC-07)

#### SEC-05: Opt-In RBAC Masking Loophole in CLI Commands

- **✅ Fixed (2026-09-13, narrower form)**: `weave serve --mcp` gained `--require-as` and `[rbac] require_identity` (`.weave/config.toml`) — when either is set and `--as` is omitted, the server refuses to start (`crates/weave-graph-cli/src/main.rs::cmd_serve`). This is the narrower recommendation below, not the literal "always construct a guard" remediation (which would have reproduced the M3.0 regression this issue's own Verified note describes) — every other RBAC-gated command's existing "no `--as` == unmasked" behavior is untouched. See §9 Phase 4 row 8.
- **⚠️ Verified (2026-09-13) — real behavior, but reconsider "Critical"/"loophole" framing**: the mechanism is accurately described (`as_subject: None` → `guard`/`mask` both `None` → full unmasked access). But `docs/impl.md`'s M3.0 entry documents this as the _deliberate, tested_ fix, not a defect: an earlier build masked the anonymous identity by default, which broke every existing command the moment `rbac` was compiled in — regardless of whether anyone had opted into enforcement — and was reverted on purpose ("masking only engages when `--as <subject>` is actually supplied; an omitted `--as` runs byte-identical to a `not(feature = "rbac")` build"), with a named regression test (`test_cli_query_export_report_and_reindex_fast_path`) guarding exactly this behavior. For a human running `weave` locally against their own checkout, "no `--as` == full access" is correct (they already have raw filesystem access to every symbol; masking would add no real boundary). The real, narrower risk this issue is pointing at: an operator standing up a **shared** `weave serve --mcp` or CI runner for multiple identities who forgets to pass `--as` gets an unmasked session — that's an operational/deployment footgun worth documenting prominently, not a code loophole to patch by inverting the default (inverting it would reproduce the exact regression M3.0 already fixed once). Recommend re-titling/re-scoping this issue as a deployment-hardening doc gap rather than a "Critical" code defect, unless the remediation is something narrower than "always construct a guard" (e.g., a `weave serve --mcp` startup warning when `--as` is omitted and `rbac` is compiled in, which doesn't touch every other RBAC-gated command's existing, tested, intentional behavior).
- **Location**: [`crates/weave-graph-cli/src/main.rs:L1304-1391`](../crates/weave-graph-cli/src/main.rs#L1304-L1391) (`cmd_query`, `cmd_report`, `cmd_export`)
- **Root Cause**:
  The product design establishes that Self-Hosted Tier (`weave-custom`) runs under mandatory query-layer RBAC masking. In `main.rs`, RBAC masking is wired via:
  ```rust
  #[cfg(feature = "rbac")]
  let guard = as_subject.map(|s| rbac::guard_for(root, Some(s)));
  let mask = guard.as_ref().map(|g| |n: &Node| g.mask_node(n));
  ```
  When a caller invokes `weave query`, `weave report`, or `weave export` without the `--as` flag, `as_subject` is `None`, evaluating `guard` and `mask` to `None`. This creates an inverted "opt-in" security model where omitting `--as` grants full unmasked admin access to all internal symbols instead of resolving to `Identity::anonymous()`.
- **Security Impact**:
  - In **Self-Hosted Tier** / Custom Mode deployments, an unauthenticated user or script gets **unmasked full admin access by simply omitting `--as`**.
  - To be secure by default, omitting `--as` must resolve to the `anonymous` identity (public contract only), rather than granting complete internal visibility.
- **Remediation**:
  - In Custom Mode builds, construct `guard_for(root, as_subject.as_deref())` unconditionally. `None` correctly resolves to `Identity::anonymous()`.
  - **Feasibility (2026-09-13) — not recommended as written**: mechanically trivial (delete the `Option`-wrapping), but doing it exactly as proposed reintroduces the precise regression `impl.md` M3.0 already fixed once (a build with `rbac` compiled would start masking `weave query`/`report`/`export` by default the moment the feature is on, breaking every existing non-`--as` invocation — the opposite of Core Invariant 8's feature-isolation requirement). "Custom Mode builds" isn't a runtime condition this code can branch on either — `--features custom` only affects what's _compiled_, not a flag any command sees at runtime, so "in Custom Mode builds, construct unconditionally" isn't actually expressible as written without a second runtime toggle. A narrower, real fix: add an opt-in `[rbac] require_identity = true` config key (or a `weave serve --mcp`-specific `--require-as` flag) that refuses to start/run without `--as` when set — gives operators of shared/multi-tenant deployments a way to close this, without changing the default for every other `rbac`-compiled repo. Low-medium effort for that narrower version.

---

#### SEC-06: Waiver Authorization Bypass via `--as` Omission

- **✅ Fixed (2026-09-13, narrower form)**: `waiver::authorize` (`crates/weave-graph-cli/src/waiver.rs`) now rejects an anonymous waiver (`as_subject: None`) only when this repo's own `[rbac.users]` config actually grants the `"allow-drift"` role to at least one subject — read via the existing `config::read_rbac_users` helper, no new config surface. A repo that never configured `allow-drift` for anyone keeps today's behavior byte-for-byte. Tests: `waiver::tests::rbac_gated::authorize_accepts_anonymous_waiver_when_config_lacks_allow_drift`, `authorize_rejects_anonymous_waiver_when_config_grants_allow_drift`. See §9 Phase 4 row 8.
- **⚠️ Verified (2026-09-13) — same design tradeoff as SEC-05, by explicit intent**: `waiver.rs::authorize` was written this session (`impl.md` M3.10) specifically mirroring M3.0's own precedent: "a no-op whenever `rbac` isn't compiled in, or `--as` was never given... following M3.0's own feature-isolation precedent exactly." This was a deliberate choice, not an oversight — the alternative (waivers always require `rbac` + an authorized `--as`, even in builds/repos that never opted into RBAC at all) would make `--allow-drift`/`--skip` silently start requiring an identity the moment `rbac` is compiled in, for every consumer of this CLI, which is the exact kind of surprise regression M3.0's own history warns against. The real risk is narrower and correctly named in the Impact bullet: a repo that _has_ configured `[rbac.users]` with role-gated waivers, and expects that to be enforced, must remember to invoke `weave check-contracts --allow-drift --as <subject>` (not bare `--allow-drift`) in every CI job — that's a real footgun worth a prominent doc callout (e.g., in `self-hosted.md`'s waiver section) rather than a code defect. If the intent is genuinely "once any role is configured for `allow-drift` anywhere in this repo's config, bare `--allow-drift` must always be rejected," that's a real, narrow, implementable change — distinct from "reject all identity-less waivers unconditionally," which would break every non-RBAC repo's existing `--allow-drift` usage.
- **Location**: [`crates/weave-graph-cli/src/waiver.rs:L21-35`](../crates/weave-graph-cli/src/waiver.rs#L21-L35)
- **Root Cause**:
  The product design specifies that contract waivers in Self-Hosted Tier are strictly authorized only if `--as <subject>` possesses the `"allow-drift"` role. However, `waiver::authorize` explicitly returns `Ok(())` if `as_subject` is `None`:
  ```rust
  #[cfg(feature = "rbac")]
  pub(crate) fn authorize(root: &Path, as_subject: Option<&str>) -> Result<(), String> {
      let Some(subject) = as_subject else {
          return Ok(()); // <--- Bypasses waiver gate!
      };
      let guard = crate::rbac::guard_for(root, Some(subject));
      if guard.can_waive() { Ok(()) } else { Err(...) }
  }
  ```
  This causes unauthenticated CLI invocations (`weave check-contracts --allow-drift`) to completely bypass role verification.
- **Security Impact**:
  - An unauthorized contractor (`carol = ["contractor"]`) who is blocked by `weave check-contracts --allow-drift --as carol` can simply run `weave check-contracts --allow-drift` (omitting `--as`) and the waiver check passes unrestricted!
- **Remediation**:
  - When `rbac` is active, waiving a CI gate must require an explicit authorized subject, rejecting anonymous waivers.
  - **Feasibility (2026-09-13) — not recommended exactly as written, same reasoning as SEC-05**: "when `rbac` is active" isn't a runtime signal — plenty of `--features custom` repos never populate `[rbac.users]` with an `"allow-drift"` role at all and use `--allow-drift` exactly as a non-rbac repo would; rejecting every identity-less waiver purely because the feature is compiled would break that population for no security gain. A real, narrower version: reject an anonymous waiver only when _this repo's own config_ actually grants `"allow-drift"` to anyone (i.e., `[rbac.users]` has at least one subject holding that role) — a real, checkable signal that this repo opted into role-gated waivers, using config the CLI already parses. Low-medium effort; unlike the literal text, doesn't regress every `rbac`-compiled-but-unconfigured repo's existing `--allow-drift` usage.

---

#### SEC-07: MCP Stdio Transport Lacks Per-Request Authentication

- **✅ Verified (2026-09-13)**: confirmed — `McpHandler::with_identity` binds one `RbacGuard` for the process's entire lifetime (`handler.rs`), called once at `cmd_serve` startup; nothing in `handle_message`/`handle_tools_call` inspects a per-call identity. Real, and an accurate statement of the one-process-one-identity model this handler deliberately uses (matches the CLI's own "one session, one identity" precedent) — genuinely a gap only for a _multi-tenant proxy in front of one `weave serve` process_, which isn't this server's stated design point.
- **Location**: [`crates/weave-graph-cli/src/main.rs:L1474-1480`](../crates/weave-graph-cli/src/main.rs#L1474-L1480) & [`crates/weave-graph-mcp/src/handler.rs`](../crates/weave-graph-mcp/src/handler.rs)
- **Root Cause**:
  The product design states that in Self-Hosted Tier, the MCP server masks responses through the session identity. However, `weave serve --mcp` accepts a single `--as <subject>` flag at process launch and initializes a static `RbacGuard`. The MCP stdio/HTTP protocol handler does not inspect per-request JSON-RPC headers or metadata, locking the entire server instance to a single caller identity.
- **Impact**:
  - Multi-tenant IDE plugins or proxy servers cannot forward client credentials per-tool call.
- **Remediation**:
  - Support client credential metadata in MCP JSON-RPC headers or request params.
  - **Feasibility (2026-09-13)**: real for the HTTP transport (a custom header per request is easy to add and read before dispatching), but the stdio transport (the primary, most-used one — Claude Desktop/Code, Cursor, etc. all launch `weave serve --mcp` over stdio) has no header concept at all; MCP's own JSON-RPC envelope has no standard per-call identity field either. A per-request identity would need either a non-standard extension to every `tools/call` request's `arguments` (invasive, and every MCP client would need to know to send it) or a session-establishment handshake beyond what `initialize` currently does. Medium-high effort, and the stdio half genuinely requires protocol-level design work, not just wiring.

---

### 5. SSO / SCIM & Role Mapping Gaps (IDP-01 to IDP-02 & RBAC-01 to RBAC-02)

#### IDP-01: Non-Standard SCIM 2.0 User Attribute & Role Ingestion

- **✅ Fixed (2026-09-13)**: `provision_request` accepts flat strings and RFC 7643 object arrays for both `roles` and `groups`, preserving groups as `group:<value>` markers for downstream mappings. See §9 Phase 2 row 4.
- **Historical verification (superseded)**: the earlier audit described the pre-fix zero-role behavior. Current regression tests cover flat/object roles and groups, and RBAC-02 verifies group markers are translated into configured capabilities.
- **Location**: [`crates/weave-graph-cli/src/rbac.rs`](../crates/weave-graph-cli/src/rbac.rs) (`provision_request`)
- **Root Cause**:
  The product design specifies that `weave rbac serve-scim` ingests user and group provisioning from enterprise IdPs (Okta, Azure AD, Google Workspace). However, `provision_request` deserializes `roles` and `groups` assuming a non-standard flat JSON string array (`["internal"]`). Enterprise IdPs conforming to RFC 7643 send complex object arrays (`[{"value": "internal", "primary": true}]`), causing JSON deserialization errors and defaulting synced users to unprivileged `reader`.
- **Impact**:
  - Standard RFC 7643 SCIM 2.0 payloads from Okta, Azure AD, and Google Workspace send complex object arrays:
    ```json
    "roles": [{"value": "internal", "primary": true}],
    "groups": [{"value": "grp-1", "display": "engineering-leads"}]
    ```
  - Valid flat and object-array values are retained; malformed values are ignored safely rather than granting a role.
- **Remediation**:
  - Keep both attribute shapes covered by the SCIM regression suite; generic SSO/OIDC/SAML remains outside this SCIM scope.

---

#### IDP-02: Unauthenticated Loopback SCIM Server

- **✅ Fixed (2026-09-13)**: `ScimServer`/`weave rbac serve-scim` now support an optional `[rbac.scim] token` requiring `Authorization: Bearer` on every request. See §9 Phase 1 row 2.
- **✅ Verified (2026-09-14)**: configured `[rbac.scim] token` is checked before mutation/read dispatch, and a real TCP test proves unauthorized requests are rejected while authorized requests succeed. An unset token retains the loopback-only compatibility mode.
- **Location**: [`crates/weave-graph-cli/src/rbac.rs`](../crates/weave-graph-cli/src/rbac.rs) (`ScimServer`)
- **Root Cause**:
  The product design specifies SCIM directory synchronization for secure user management. `ScimServer` binds a loopback HTTP socket and optionally validates an `Authorization: Bearer <token>` header before processing mutation endpoints (`POST /Users`, `POST /sync`).
- **Impact**:
  - Any local unprivileged process or multi-tenant container sharing the host network namespace can issue provisioning mutations and elevate its subject to `"internal"`.
- **Remediation**:
  - Keep the optional token configured for any deployment where another local process is not fully trusted.

---

#### RBAC-01: Binary Role Model Collapse

- **✅ Verified (2026-09-13) — accurate, and now the documented reality everywhere else too**: `Identity::is_internal`/`Identity::can_waive` (`weave-graph-core/src/rbac.rs`) are the only two role strings this engine reads differently from any other; this was independently confirmed and is now stated plainly across `docs/product/{configuration,self-hosted,features,cli-reference}.md` after this session's doc-accuracy pass (they previously described a fictional per-role `mask = [...]` permission system). Whether this is a "gap" to fix or the intended minimal design is a real product decision, not a bug in the code matching its own docs — but the current docs and this issue now agree on what the code actually does.
- **Location**: [`crates/weave-graph-core/src/rbac.rs`](../crates/weave-graph-core/src/rbac.rs) (`RbacGuard::visible`)
- **Root Cause**:
  The product design establishes that `RbacGuard` manages visibility across distinct roles. However, `RbacGuard::visible` implements a binary evaluation: `self.identity.is_internal() || (self.is_public)(node)`. The engine only recognizes `"internal"` and `"allow-drift"`, collapsing all custom roles (`contractor`, `billing-team`, `security-auditor`) into unprivileged `anonymous` visibility without path-prefix scoping.
- **Impact**:
  - Only two strings (`"internal"` and `"allow-drift"`) have semantic meaning in the engine.
  - Granular enterprise roles (e.g. `billing-team`, `security-auditor`, `contractor`) are completely ignored and treated identically to unauthenticated `anonymous` users.
  - Path-scoped access control (e.g., granting a team read access to `src/payments/**` while masking `src/auth/**`) is impossible.
- **Remediation**:
  - Support path-prefix role mapping in `[rbac.roles]` (e.g. `billing = ["src/billing/**", "src/shared/**"]`).
  - **Feasibility (2026-09-13)**: real, but bigger than a config addition — it's a design change to the masking primitive itself. `RbacGuard::new(identity, is_public)` takes one `is_public` closure shared by every non-`"internal"` identity; per-role path scoping means `is_public` would need to depend on _which_ role(s) the specific identity holds, not just be a fixed function of the node. That's a real API change to `RbacGuard`/`guard_for`, touching every call site that builds a guard (`query`, `report`, `export`, `search`, `serve --mcp`, `policy lint`/`drift`, `blast`/`check-contracts`'s waiver check). Medium-high effort, genuine design work, not just wiring a new config table. Also note: this is a repeat of an earlier, now-corrected fictional `[rbac.roles.*].mask = [...]` table a prior audit briefly implied existed — worth deciding deliberately whether to actually build this, rather than re-adding it because a doc once claimed it was already there.

---

#### RBAC-02: Lack of Enterprise Group-to-Capability Mapping

- **✅ Fixed (2026-09-14)**: `[rbac.group_mappings]` is parsed and applied during guard construction. Direct roles remain intact, mapped roles are deduplicated, malformed entries are ignored, and focused ingestion/authorization tests pass.
- **Location**: [`crates/weave-graph-cli/src/config.rs`](../crates/weave-graph-cli/src/config.rs) (`read_rbac_users`)
- **Root Cause**:
  The product design notes that SCIM synchronizes IdP user/group memberships into `.weave/rbac-directory.toml`. Direct `[rbac.users]` assignments are now supplemented by a group-mapping translation layer that maps directory markers to Weave roles.
- **Impact**:
  - Directory groups can be mapped to Weave capabilities (`allow-drift`, `internal`) without per-user overrides.
- **Remediation**:
  - Keep `[rbac.group_mappings]` versioned with deployment policy and test mappings whenever IdP group names change.

---

### 6. Policy-Lint, Provenance & Hub Gaps (POL-01 to POL-05 & PROV-01, FED-01, HUB-01 to HUB-03)

#### POL-01: Masked CI Policy Linting Yields False Negatives

- **✅ Verified (2026-09-13) — real, mechanism confirmed; remediation cites a flag that doesn't exist**: read `visible_view` (`policy.rs:197-224`) directly — it drops hidden nodes AND any edge touching one from _both_ endpoints' visible-id set, so a `disallow` rule can never see an edge crossing into a masked module; `cmd_policy_lint` then genuinely reports "✓ no boundary violations" in that case. Confirmed real. However, the proposed remediation ("treat `skipped_edges > 0` as inconclusive when `--strict` is passed") references a `--strict` flag on `weave policy lint` that does not exist — today `weave policy lint` always exits non-zero on any violation and has no severity-mode flag at all (confirmed: zero `--strict` anywhere in `main.rs`'s `Commands::PolicyAction` or `policy.rs`). Rephrase the remediation as "add a mode/flag" (net-new), not "when `--strict` is passed" (implying one already exists).
- **Location**: [`crates/weave-graph-cli/src/policy.rs`](../crates/weave-graph-cli/src/policy.rs) (`cmd_policy_lint`)
- **Root Cause**:
  The product design specifies that Self-Hosted Tier boundary linting evaluates policy rules over the visible graph while tracking skipped counts. However, when running `weave policy lint --as <contractor>`, `cmd_policy_lint` filters edges through `RbacGuard` before checking `BoundaryRule::Disallow` / `Require`. Edges connecting to or from hidden nodes are skipped:
  ```rust
  if view.hidden_nodes > 0 || view.skipped_edges > 0 {
      println!("  {} edge(s) and {} symbol(s) skipped (rbac-masked)", view.skipped_edges, view.hidden_nodes);
  }
  ```
  Because the CLI exits with code 0 (`✓ no boundary violations`) despite skipped edges, illegal cross-boundary dependencies involving private components pass CI silently unless `--strict` is enforced.
- **Security & Integrity Impact**:
  - If a prohibited cross-boundary edge exists between a public module and a private module (e.g., `src/ui/widget.rs -> src/billing/secret.rs`), a restricted identity sees **0 violations** and a green checkmark (`✓ no boundary violations`).
  - Running policy gates under restricted service accounts produces false compliance verification.
- **Remediation**:
  - Require an `internal` role for CI policy gating, or treat `skipped_edges > 0` as an inconclusive/warning exit code when `--strict` is passed.
  - **Feasibility (2026-09-13)**: the second option is real and low effort once the wording is fixed — there is no existing `--strict` flag to "pass" (see this issue's own Verified note), so the actual work is _adding_ a new flag (e.g. `--fail-on-masked`) to `PolicyAction::Lint` and checking `view.skipped_edges > 0` under it in `cmd_policy_lint` — both values are already computed and available at that call site (`policy.rs`), just not currently acted on. The first option ("require `internal` role") is simpler code but a bigger behavioral demand — it would make `weave policy lint` refuse to run at all for any non-internal identity, foreclosing the "advisory scan by a restricted service account" use case entirely rather than just flagging it as incomplete.

---

#### POL-02: Structural Policy Boundaries Blind to High Semantic Coupling

- **✅ Verified (2026-09-13)**: confirmed — `BoundaryRule`/`lint` (`weave-graph-core/src/policy.rs`) only ever inspect `Edge` records (real AST call/import/reference edges); there is no code path from `policy.rs` into `vec_chunks` or any embedding distance computation. Real, accurately-scoped gap (a genuinely new capability, not a bug).
- **Location**: [`crates/weave-graph-core/src/policy.rs`](../crates/weave-graph-core/src/policy.rs) (`lint`)
- **Root Cause**:
  The product design defines both boundary linting and vector embedding capabilities in the Self-Hosted Tier. However, `BoundaryRule::Disallow` in `policy.rs` checks only explicit syntactic AST references (`Edge::kind` = call, import, ref). It does not interface with the vector embeddings in `vec_chunks` to detect semantic drift or high conceptual coupling across forbidden architectural boundaries.
- **Architectural Impact**:
  - If two modules are forbidden from depending on one another, but duplicate logic, shared schema conventions, or dynamic string reflection bridge the modules, syntactic linting reports clean compliance.
- **Remediation**:
  - Add optional semantic drift checks: flag pairs of symbols across `Disallow` boundaries whose vector cosine distance falls below a similarity threshold (e.g. `similarity > 0.88`).
  - **Feasibility (2026-09-13)**: real, but a genuinely new cross-feature integration, not a small addition — `weave-graph-core::policy` (feature `policy-lint`) has no dependency on `vector`-feature types (`vec_chunks`, embeddings) today, and `weave-graph-cli::policy.rs` doesn't open the vector store at all. This needs `policy-lint` to gain an optional dependency on `vector`-feature machinery (mutual feature-gating both ways, similar to how `vector` already depends on `fts`), plus a real decision on where the O(boundary-pairs × chunk-pairs) cosine comparison runs without becoming a CI-time cost blowup on large repos. Medium-high effort, real design work.

---

#### POL-03: RBAC-Masked Views Skew Cycle and Orphan File Drift Signals

- **✅ Fixed (2026-09-13)**: `cmd_policy_drift` now annotates orphans that only appear because masking severed their real inbound edges. See §9 Phase 2 row 3.
- **✅ Verified (2026-09-13)**: same `visible_view` mechanism confirmed for POL-01 applies identically to `cmd_policy_drift` (it calls the same `visible_view` helper before `find_cycles`/`orphan_files`) — a real public utility whose only callers sit in a masked module will show 0 visible inbound edges to a non-`internal` identity, exactly as described. Real gap. Note `weave policy drift` is always advisory (never fails CI, no exit-code implication either way) — this affects the _signal's accuracy_, not a false CI pass, which is a materially smaller-severity version of the risk POL-01 describes.
- **Location**: [`crates/weave-graph-core/src/policy.rs`](../crates/weave-graph-core/src/policy.rs) (`find_cycles`, `orphan_files`)
- **Root Cause**:
  The product design states that Architecture Drift (`weave policy drift`) computes Tarjan SCC cycles and orphan files over the visible subgraph. In `policy.rs`, `find_cycles` and `orphan_files` execute after `RbacGuard` pruning. Severing masked internal edges breaks closed cycle paths and leaves public symbols with only private callers showing 0 in-degree, generating false orphan alerts.
- **Impact**:
  1. **Cycle Masking**: An architectural cycle that passes through an internal module is severed when viewed by an external role, hiding architectural debt.
  2. **False Orphan Alerts**: A public utility file whose sole callers are inside private modules will report zero inbound edges, falsely classifying it as an orphan file.
- **Remediation**:
  - Annotate orphan reports with `(has hidden inbound edges)` when masked edges target the file.
  - **Feasibility (2026-09-13)**: real and genuinely low effort — `cmd_policy_drift` already has both the masked `view` and (via a second, unmasked `visible_view(&storage, None)` call) the full graph available in the same function; diffing "orphan in the masked view but not in the unmasked view" is a small addition to `policy.rs`, no change needed to `weave_graph_core::policy::orphan_files` itself. Cheapest real fix in this whole register.

---

#### POL-04: Architectural Policies Lack Role Ownership & Role Exemptions

- **✅ Verified (2026-09-13)**: confirmed — `BoundaryRule`/`Boundary` (`weave-graph-core/src/policy.rs`) have exactly two fields, `from`/`to` path strings; no `owner_role`/`allowed_roles` field exists on any policy type, nor in the YAML parser (`policy.rs`'s `RuleEntry`/`BoundaryYaml` in the CLI crate). Real, net-new capability gap.
- **Location**: [`crates/weave-graph-core/src/policy.rs`](../crates/weave-graph-core/src/policy.rs) (`BoundaryRule`) & [policy.rs](../crates/weave-graph-cli/src/policy.rs)
- **Root Cause**:
  The product design specifies role-aware boundary evaluation. However, `BoundaryRule` in `crates/weave-graph-core/src/policy.rs` is defined strictly via path string prefixes (`from: "src/ui", to: "src/db"`). It lacks fields for `allowed_roles` or `owner_role`, preventing teams from declaring authorized cross-boundary exceptions for specific engineering roles.
- **Impact**:
  - Policy engine cannot enforce module ownership (e.g., `owner_role: "core-infrastructure"`).
  - Cannot specify role-based boundary exemptions (e.g., disallow `ui -> db` except for developers with `data-engineer` role).
- **Remediation**:
  - Extend policy schema to support `allowed_roles` and `owner_role` attributes on boundary rules.
  - **Feasibility (2026-09-13)**: real, low-medium effort — simpler than it first looks, since `allowed_roles`/`owner_role` describe the _caller's_ identity (the `--as <subject>` running `weave policy lint`), not per-edge code authorship. The schema extension (`BoundaryYaml`/`RuleEntry` in `weave-graph-cli::policy.rs`, `BoundaryRule`/`Boundary` in `weave-graph-core::policy.rs`) is additive and `#[serde(default)]`-backward-compatible. Evaluation just needs `cmd_policy_lint` to check the bound identity's roles against a rule's `allowed_roles` before counting its violations — the same "identity already resolved, check its roles" shape `waiver::authorize`/`can_waive` already use, not new data the graph model lacks.

---

#### POL-05: Waiver Role Hierarchy & Environment Bypass Audit Gaps

- **✅ Verified (2026-09-13) — real behavior, but remediation names a nonexistent env var**: confirmed — `require_reason` (`waiver.rs`) is only invoked on the CLI-flag path (`--allow-drift`/`--allow-drift-for`/`--skip`); the `WEAVE_SKIP_CONTRACTS`/`WEAVE_SKIP_BLAST`/`WEAVE_ALLOW_DRIFT_REPOS` env-var paths never call it. This is stated as a deliberate scope line in `impl.md` M3.10 ("env-var-triggered waivers don't need one — the env var itself is the audit trail"), not an oversight, but the tradeoff is real and worth this issue's scrutiny. Two corrections to the specifics: the actual env var is `WEAVE_ALLOW_DRIFT_REPOS` (a repo allow-list), not a boolean `WEAVE_ALLOW_DRIFT`; and there is no `WEAVE_WAIVER_REASON` env var anywhere in the code — `require_reason` only ever reads a CLI `--reason` value. If mandatory-reason-for-env-var-waivers is wanted, it needs a new env var, not wiring an existing one.
- **Location**: [`crates/weave-graph-cli/src/waiver.rs`](../crates/weave-graph-cli/src/waiver.rs) (`authorize`, `require_reason`)
- **Root Cause**:
  The product design specifies that waivers require both the `allow-drift` role and an explicit reason, whether invoked via CLI flags (`--reason`) or environment variables (`WEAVE_WAIVER_REASON`). In `waiver.rs`, `require_reason` is only executed when parsing the `--allow-drift` CLI flag. When `WEAVE_ALLOW_DRIFT=1` is set, the CLI skips reason validation, omitting audit trails in automated CI environments.
- **Impact**:
  - CI runners using environment variables leave no structured audit reason in markdown waiver notices.
- **Remediation**:
  - Require `WEAVE_WAIVER_REASON` when `WEAVE_ALLOW_DRIFT` is set.
  - **Feasibility (2026-09-13)**: as written this references two env vars that don't exist (see this issue's own Verified note — the real ones are `WEAVE_SKIP_CONTRACTS`/`WEAVE_ALLOW_DRIFT_REPOS`, and there's no `WEAVE_WAIVER_REASON` anywhere). The real version — reading an env var for the reason text and requiring it alongside `WEAVE_ALLOW_DRIFT_REPOS`/`WEAVE_SKIP_CONTRACTS`/`WEAVE_SKIP_BLAST` — is mechanically trivial (`waiver.rs` already has `require_reason`, this just needs a second call site for the env-var path). But it's a deliberate reversal of `impl.md` M3.10's stated design ("env-var-triggered waivers don't need one — the env var itself is the audit trail"), not a bug fix — decide explicitly whether that tradeoff should change before implementing, since M3.10's own tests currently assert the _opposite_ (`WEAVE_SKIP_BLAST` succeeding with no reason).

---

#### FED-01: Cross-Repo Boundary Rules Blind in Multiple Mode

- **✅ Verified (2026-09-13)**: confirmed — `cmd_policy_lint`/`cmd_policy_drift` (`policy.rs`) both call only `crate::open_storage_for_read(root)`, the single local repo's own storage; no `federation::open_federated_storage` call or `[federation] linked_repos` read anywhere in `policy.rs`. Real gap, net-new scope (not a regression).
- **Location**: [`crates/weave-graph-cli/src/policy.rs`](../crates/weave-graph-cli/src/policy.rs) (`cmd_policy_lint`)
- **Root Cause**:
  The product design describes Multiple Mode as federating sibling directories configured in `[federation] linked_repos`. However, `cmd_policy_lint` in `policy.rs` opens only the single local repository database via `open_storage_for_read(root)`, ignoring linked repository graphs and cross-repo monikers during policy evaluation.
- **Mode & Architectural Impact**:
  - In **Multiple Mode** (`mode = "multiple"`), teams cannot declare architectural boundaries across federated repositories (e.g., forbidding `frontend-repo/src/views` from calling `billing-repo/src/internal_db`).
- **Remediation**:
  - Allow `policy.yaml` to specify repo-scoped boundary endpoints (`from: "repo-a/src/views", to: "repo-b/src/db"`) and evaluate against the fused federated graph.
  - **Feasibility (2026-09-13)**: real, medium effort, and grounded in existing primitives rather than starting from zero — `federation::open_federated_storage`/`repo_contract_map` already produce a composite graph with repo-labeled nodes and `CROSS_REPO` edges (built for `weave check-contracts --scoped` and `weave plan-migration`). `cmd_policy_lint`/`cmd_policy_drift` would need a new `--federated` path that opens that composite instead of `open_storage_for_read(root)`, and `BoundaryYaml`'s `from`/`to` parsing needs a `repo/path` prefix convention (`in_module`'s prefix-match logic already generalizes to this once nodes carry a repo-qualified path). Real work, but the federation substrate this needs already exists and is tested — not a from-scratch feature.

---

#### PROV-01: Snapshot Provenance Verifier Unwired in Hub Registry

- **✅ Fixed (2026-09-13)**: the design decision this issue's own feasibility note called for — "a registry-side config knob for a deployment-supplied verifier/key" — is made and implemented: `Registry::with_provenance_verifier(Arc<dyn SnapshotProvenanceVerifier>)` (new builder method, `crates/weave-graph-hub/src/registry.rs`) lets a deployment bind its own secret via `MockSnapshotProvenanceVerifier::with_key(<secret>)` (never the mock's own well-known default key — `with_key` already existed for exactly this). `push_complete` now verifies the spooled payload against the configured verifier _before_ the head/rate-limit state advances (new `PushDecision::SignatureInvalid`, mapped to HTTP `400` in `server.rs`); a signature is hex-encoded bytes over the wire (`decode_hex`), matching the raw `Vec<u8>` `sign_snapshot` already returns. `weave-registry` gained a new `--provenance-key <secret-u64>` flag (mirroring `--auth-token`'s HUB-02 precedent exactly) — omitting it keeps every push unverified, byte-identical to before. Tests: 7 in `registry::tests::provenance_gated` (correct signature accepted; missing/wrong-key/wrong-payload/malformed-hex signatures rejected; a rejected push never advances the head or commits) plus 2 real-TCP tests in `server::tests` (`push_with_a_missing_signature_returns_400_when_a_verifier_is_configured`, `push_with_a_valid_signature_is_accepted_when_a_verifier_is_configured`) and 1 in `weave-registry`'s own `tests::parse_args_accepts_an_optional_provenance_key`. Default (no `--provenance-key`) behavior confirmed unchanged: the full `weave-graph-hub` suite (59 tests) and `weave-registry` binary tests pass identically with and without the flag. **Scope note**: this closes the "hub server accepts uploads without verifying" gap honestly — it does not, and cannot, provide non-repudiation (a shared secret key, not an asymmetric signature); that distinction is now stated plainly in the CLI flag's own help text rather than implied away.
- **✅ Verified (2026-09-13)**: confirmed — `grep -rn "verify_snapshot" crates/weave-graph-hub/src/*.rs` finds only the trait/impl definitions in `provenance.rs`; zero call sites in `server.rs` or `registry.rs`. `push_complete`/`commit_job` persist whatever `X-Weave-Signature` value arrives as an opaque `.sig` sidecar and never check it. This is distinct from — and not fixed by — this session's M3.6 work, which added the _client-side_ `weave sync push --signature` seam (a caller can now attach a signature) but never touched server-side verification; this issue's finding stands exactly as written. Real, confirmed gap, high severity is justified. Terminology note: `provenance.rs`'s own `merkle_root()` function is a two-stage FNV-1a hash chain (`fnv1a(&bytes, 0)` then `fnv1a(payload, that)`), not an actual Merkle tree (no branching/leaf hierarchy, no partial-proof capability) — "Merkle" here is this codebase's own internal naming choice for a flat combined-hash signature, worth knowing before assuming Merkle-tree properties (e.g. proving one chunk without the whole payload) are available.
- **Location**: [`crates/weave-graph-hub/src/server.rs`](../crates/weave-graph-hub/src/server.rs) & [`registry.rs`](../crates/weave-graph-hub/src/registry.rs)
- **Root Cause**:
  The product design defines Snapshot Provenance as verifying Merkle root cryptographic signatures over incoming `(repo, sha, payload)` archives. `SnapshotProvenanceVerifier` is implemented in `crates/weave-graph-hub/src/provenance.rs`, but `RegistryServer` request handlers and `Registry::push` never call `verify_snapshot` on `POST /snapshots/{repo_id}/{sha}.tar.zst` payloads before committing them to disk spools.
- **Mode & Security Impact**:
  - In **Self-Hosted Tier** (`--features custom`), snapshots pushed to centralized hub instances bypass Merkle root cryptographic verification, allowing tampered or forged graph databases to be committed to the registry.
- **Remediation**:
  - Wire `SnapshotProvenanceVerifier` into `handle_snapshot_push` before enqueuing write jobs into per-repo disk spools.
  - **Feasibility (2026-09-13) — mechanically easy, but doesn't add real security on its own**: calling `verify_snapshot` in `push_complete`/`commit_job` (`registry.rs`) before committing is a small, local change — the signature already arrives via `X-Weave-Signature` and is already persisted as a `.sig` sidecar, so the plumbing exists. The real blocker is key distribution, not wiring: the only shipped `SnapshotProvenanceVerifier` is `MockSnapshotProvenanceVerifier`, whose signing key is a well-known public constant baked into the OSS binary (this is _why_ `weave sync push`'s own client side deliberately never signs with it by default — see `impl.md` M3.6). Verifying against that same public-key mock would be pure security theater: any pusher can forge a signature that "verifies," so the registry would look protected while being exactly as open as it is today. Real remediation needs a registry-side config knob for a deployment-supplied verifier/key (matching the "BYO signer" shape `weave sync push --signature` already establishes client-side), not just calling the existing mock's `verify_snapshot`.

---

#### HUB-01: Hub Canvas Endpoint Bypasses RBAC & Policy Filters

- **✅ Fixed (2026-09-14)**: `CanvasAuthorizer` now runs before serialization for both single-repository and mesh canvas routes. Mesh requests apply an optional repository gate and module-label filter while constructing bands, so denied repositories and modules never enter the response. A real TCP integration test covers both gates and verifies the serialized body contains neither denied repo nor module data.
- **Historical verification (superseded)**: the original implementation read raw nodes and edges without a visibility boundary. The callback boundary below replaces that behavior without coupling the Hub crate to CLI RBAC types.
- **Location**: [`crates/weave-graph-hub/src/canvas.rs`](../crates/weave-graph-hub/src/canvas.rs)
- **Root Cause**:
  The product design requires that architecture exports in Self-Hosted Tier emit LOD 1 diagrams with masked private subgraphs. The Hub keeps storage and policy implementations decoupled, so `RegistryServer` accepts an injected `CanvasAuthorizer` and applies it at the response boundary for both single-repository and mesh routes.
- **Mode & Security Impact**:
  - Without an authorizer, the endpoint remains intentionally unauthenticated and exposes the published LOD 1 canvas. Deployments requiring per-identity masking must bind `CanvasAuthorizer` together with the Hub bearer-token gate.
- **Remediation**:
  - Keep the LOD 1 JSON Canvas representation and inject a deployment-specific authorizer at server construction.
  - **Implementation note (2026-09-14)**: the endpoint remains LOD 1 JSON Canvas. `CanvasAuthorizer` is intentionally injected by the embedding server, keeping Hub independent of CLI RBAC types while allowing callers to bind identity and policy at the query boundary. The default remains unchanged when no authorizer is configured.

---

#### HUB-02: Unauthenticated Hub Transport Exposure

- **✅ Fixed (2026-09-13)**: `weave-registry --auth-token` now gates every route on `Authorization: Bearer`; `HubClient`/`weave sync` attach it via `.weave/config.toml`'s `[hub] token`. See §9 Phase 1 row 1.
- **✅ Verified (2026-09-14)**: bearer validation is now performed in `handle_connection` before request bodies are read. `RegistryServer::bind_with_token` makes the gate opt-in, while the existing loopback-only unauthenticated mode remains available for local deployments. Client configuration passes the same token on sync requests.
- **Location**: [`crates/weave-graph-hub/src/server.rs`](../crates/weave-graph-hub/src/server.rs)
- **Root Cause**:
  The product design specifies token-authenticated HTTP communication for Centralized Hub operations. The registry now validates an optional bearer token at the request boundary; deployments that omit the token retain the loopback-only compatibility mode.
- **Mode & Security Impact**:
  - Token-enabled deployments reject missing or invalid credentials before reading request bodies. Unconfigured deployments must remain loopback-only because any local process can otherwise read published graphs.
- **Remediation**:
  - Keep `bind_with_token` wired to deployment configuration whenever the registry listens beyond a trusted loopback boundary.

---

#### HUB-03: Lack of Centralized Mesh Policy Linting

- **✅ Verified (2026-09-13)**: confirmed — `server.rs`'s routing (`handle_connection`) only recognizes snapshot (`/snapshots/...`), canvas (`/repos/{id}/canvas`, `/mesh/canvas/...`, added this session), and webhook (`/repos/{id}/webhook`, added this session) paths; no policy-related route exists. Real, net-new capability gap — and note it would need FED-01's cross-repo policy-lint capability to exist client-side first (or a from-scratch server-side re-implementation), since today's `weave policy lint` has no federated/multi-repo mode to expose remotely.
- **Location**: [`crates/weave-graph-hub/src/server.rs`](../crates/weave-graph-hub/src/server.rs)
- **Root Cause**:
  The product design specifies macro-mesh policy linting across multiple repositories ingested into the centralized Hub. However, `weave-graph-hub/src/server.rs` only defines routes for snapshot sync, webhooks, and canvas rendering, lacking a `/mesh/policy-lint` HTTP endpoint to evaluate global `policy.yaml` boundary rules across the aggregate multi-repo graph.
- **Mode & Governance Impact**:
  - In **Self-Hosted Tier**, enterprise platforms cannot run organization-wide macro-policy checks across all registered microservice snapshots in one unified call.
- **Remediation**:
  - Expose `GET /mesh/policy-lint` to evaluate global boundary rules against the aggregate multi-repo graph.
  - **Feasibility (2026-09-13)**: blocked on FED-01 — there is no federated/cross-repo policy-lint capability anywhere yet (client-side or otherwise) for this endpoint to expose. Building the endpoint before FED-01 exists would mean re-implementing federated boundary evaluation from scratch inside `weave-graph-hub` (which doesn't depend on `weave-graph-core::policy` today either), duplicating whatever FED-01 eventually builds client-side. Do FED-01 first; this becomes a thinner wrapper once it exists. Also inherits HUB-02's exposure concern one level up — a mesh-wide policy view across every registered repo is a bigger information-disclosure surface than the single-repo canvas HUB-01 already flags, so it shouldn't ship before HUB-02's auth either.

---
