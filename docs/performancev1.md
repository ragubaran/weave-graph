# Weave Graph Performance & Profiling Analysis (v1)

> **Test Environment**: Remote Linux x86_64 VM (`vmi3759337`), 6 vCPUs, 11 GiB RAM (`11,960 MiB`), 8 GiB swap, Rust `1.100.0`, `perf` `6.8.12`.  
> **Revision**: Measured on `b971593` (after closing the 5-item §7 optimization roadmap: single-pass `edges.spill`, capped `AMBIGUOUS_HEURISTIC` fan-out, lazy CSR loading in `serve --mcp`, `vector.allow_mock` gate on `vec_chunks`, and contentless-delete FTS5 `content=''`, `contentless_delete=1`), compared directly against the pre-optimization baseline.

> **Naming**: `weave-core`, `weave-team` and `weave-custom` below are `--no-default-features` (8-language) builds of the minimal, `team` and `custom` feature sets. Only `team` and `custom` correspond to a release tier (`weave`, `weave-custom`); `weave-core` is a size and memory profile, not a tier.

---

## 1. Executive Summary (Post-Optimization `b971593`)

1. **Compact Binary Footprint**: All 8-language (`--no-default-features`) builds remain under the `< 15 MiB` envelope on Linux x86_64 — `weave-core` is **`12.84 MiB`**, `weave-team` is **`13.45 MiB`**, `weave-custom` is **`13.89 MiB`**, and `custom,hygiene` is **`13.92 MiB`** (`+28.19 KiB` delta). The archives that actually ship keep Cargo defaults on (extended languages) and are larger: see §11.2. `team`/`custom` gained default features afterward; current sizes are in §12.12.
2. **`kubernetes/kubernetes` (`383 MiB` / `32,124` files) — 21× Faster & 33× Smaller DB**:
   - **Core build (`weave-core`)**: Indexing dropped from `~27m` / `~2.77 GiB` RSS / `9.86 GiB` DB (`91.8M` edges) to **`1m16.40s` (`76.39 s`)**, **`209.4 MiB`** peak RSS, and **`303.5 MiB`** `.weave/graph.db` (`1,750,686` edges).
   - **Custom (`weave-custom`)**: Indexed `18,926` files (`211,159` symbols) in **`2m00.56s` (`120.51 s`)**, **`267.0 MiB`** peak RSS, and **`399.2 MiB`** `.weave/graph.db`.
   - **MCP**: Went from `> 25 s` timeout to **`3.96 s`** (`core`, `111.6 MiB` RSS) and **`3.77 s`** (`custom`, `112.8 MiB` RSS).
3. **`torvalds/linux` (`1.9 GiB` / `97,313` files) — Sub-1 GiB Core DB & 2.27× Smaller Custom DB**:
   - **Core build (`weave-core`)**: Indexed `65,922` files (`1,363,307` symbols, `4,420,838` edges) in **`5m01.33s` (`301.27 s`)** (`-40.8%`), **`307.8 MiB`** peak RSS (`-42.4%`), and **`972.7 MiB`** (`< 1 GiB`) `.weave/graph.db`.
   - **Custom (`weave-custom`)**: Indexed `65,931` files (`1,363,307` symbols, `4,422,142` edges) in **`8m46.20s` (`526.03 s`)** (`-24.2%`), **`1,261.4 MiB`** peak RSS, and **`1.31 GiB`** `.weave/graph.db` (**`2.27×` smaller** than `2.98 GiB`, eliminating `890 MiB` `symbol_fts_content` and `586 MiB` `vec_chunks`).
4. **Sub-10 ms Local Accuracy & MCP Speed**: On a multi-language (Rust, TypeScript, Python) ground-truth corpus, `weave query callers(...)` achieved **100.0% recall (8/8 TP, 0 FN)** in **`7.46–9.06 ms`** per CLI call, and batched MCP calls averaged **`1.64–2.83 ms/call`**.

---

## 2. Package / Binary Sizes (Linux x86_64)

Built with `cargo build --release -p weave-graph-cli --no-default-features ...` (`opt-level = 3`, `lto = "fat"`, `codegen-units = 1`, `panic = "abort"`, `strip = true`):

| Build | Cargo Features | Binary Size (Bytes) | Binary Size (MiB) | Delta vs `core` |
| :--- | :--- | ---: | ---: | ---: |
| **Core build (`core`)** | `--no-default-features` | `13,465,904` | `12.84 MiB` | Baseline |
| **Standard (`team`)** | `--no-default-features --features team` | `14,104,104` | `13.45 MiB` | `+623.24 KiB` |
| **Custom (`custom`)** | `--no-default-features --features custom` | `14,566,984` | `13.89 MiB` | `+1.05 MiB` |
| **Custom + Hygiene** | `--no-default-features --features "custom,hygiene"` | `14,595,848` | `13.92 MiB` | `+1.08 MiB` (`+28.19 KiB` over `custom`) |

These are 8-language builds, measured at revision `b971593`. `release.yml` builds without `--no-default-features`, so the published archives include the extended languages; their measured sizes are in §11.2. `team`/`custom` gained default features afterward (`viz`/`watch`; `custom` also `framework-routes`); see §12.12 for current sizes.

---

## 3. Large Repository Benchmarks (~500 MB & 1 GB+ Tiers)

### 3.1 Corpus Summary

| Tier | Repository | Working Tree Size | Total Repo (incl. `.git`) | Total Files | Dominant Languages |
| :--- | :--- | ---: | ---: | ---: | :--- |
| **~500 MB** | `kubernetes/kubernetes` (`--depth 1`) | `383 MiB` | `435 MiB` | `32,124` | Go (`vendor/`, `staging/`, `pkg/`) |
| **1 GB+** | `torvalds/linux` (`--depth 1`) | `1.9 GiB` | `2.1 GiB` | `97,313` | C (`drivers/`, `arch/`, `fs/`), headers, Rust, Python |

### 3.2 Indexing Speed, Peak RSS, and Index Size (`b971593`)

| Repository & Tier | Indexed Files | Symbols | Edges | Wall-Clock Time | Peak RSS | `.weave/graph.db` Size |
| :--- | ---: | ---: | ---: | ---: | ---: | ---: |
| `kubernetes` (`weave-core`) | `18,369` | `211,159` | `1,750,686` | `1m16.40s` (`76.39 s`) | `209.4 MiB` (`214,468 KB`) | `303.5 MiB` (`318,271,488 B`) |
| `kubernetes` (`weave-custom`) | `18,926` | `211,716` | `1,821,171` | `2m00.56s` (`120.51 s`) | `267.0 MiB` (`273,408 KB`) | `399.2 MiB` (`418,611,200 B`) |
| `torvalds/linux` (`weave-core`) | `65,922` | `1,363,307` | `4,420,838` | `5m01.33s` (`301.27 s`) | `307.8 MiB` (`315,224 KB`) | `972.7 MiB` (`1,019,981,824 B`) |
| `torvalds/linux` (`weave-custom`) | `65,931` | `1,363,307` | `4,422,142` | `8m46.20s` (`526.03 s`) | `1,261.4 MiB` (`1,291,720 KB`) | `1.31 GiB` (`1,409,253,376 B`) |

### 3.3 Before vs. After Optimization Comparison

| Benchmark | Metric | Pre-Optimization | Post-Optimization (`b971593`) | Improvement |
| :--- | :--- | ---: | ---: | :--- |
| `kubernetes` (`core`) | Wall-clock time | `~27m` | `1m16.40s` | **`~21.2×` faster** |
| `kubernetes` (`core`) | Peak RSS | `~2.77 GiB` | `209.4 MiB` | **`13.5×` lower RSS** |
| `kubernetes` (`core`) | `.weave/graph.db` | `9.86 GiB` (`91.8M` edges) | `303.5 MiB` (`1.75M` edges) | **`33.3×` smaller DB** |
| `kubernetes` (`core`) | MCP `weave_repo_map` | `> 25 s` timeout | `3.96 s` (`111.6 MiB` RSS) | **Timeout eliminated** |
| `torvalds/linux` (`core`) | Wall-clock time | `8m28.83s` (`508.68 s`) | `5m01.33s` (`301.27 s`) | **`1.69×` faster** (`-40.8%`) |
| `torvalds/linux` (`core`) | Pass 2 (`edges_ms`) | `232,898 ms` | `72,901 ms` | **`3.19×` faster** (`edges.spill`) |
| `torvalds/linux` (`core`) | Peak RSS | `534.6 MiB` | `307.8 MiB` | **`-42.4%` RSS** |
| `torvalds/linux` (`core`) | `.weave/graph.db` | `1.16 GiB` | `972.7 MiB` | **`-18.1%` DB** (`< 1 GiB`) |
| `torvalds/linux` (`custom`) | Wall-clock time | `11m34.52s` (`694.30 s`) | `8m46.20s` (`526.03 s`) | **`1.32×` faster** (`-24.2%`) |
| `torvalds/linux` (`custom`) | `.weave/graph.db` | `2.98 GiB` | `1.31 GiB` | **`2.27×` smaller DB** (`-56.0%`) |
| `torvalds/linux` (`core`/`custom`) | MCP session | `20.10 s` / `23.70 s` | `13.34 s` / `15.55 s` | **`-33.6%` / `-34.4%` latency** |

### 3.4 `WEAVE_INDEX_TIMINGS=1` Stage Breakdown (`b971593`, 6 threads)

| Pipeline Stage | `k8s` (`core`) | `k8s` (`custom`) | `linux` (`core`) | `linux` (`custom`) |
| :--- | ---: | ---: | ---: | ---: |
| `nodes_ms` | `45,008` (`62.7%`) | `47,279` (`39.5%`) | `202,409` (`68.8%`) | `202,870` (`38.7%`) |
| `project_index_ms` | `949` (`1.3%`) | `755` (`0.6%`) | `6,767` (`2.3%`) | `5,641` (`1.1%`) |
| `edges_ms` | `22,230` (`31.0%`) | `24,283` (`20.3%`) | `72,901` (`24.8%`) | `72,564` (`13.8%`) |
| `recreate_indexes_ms` | `3,272` (`4.6%`) | `3,473` (`2.9%`) | `11,220` (`3.8%`) | `11,600` (`2.2%`) |
| `optional_ms` (FTS5) | `0` (`0.0%`) | `41,665` (`34.8%`) | `0` (`0.0%`) | `224,508` (`42.8%`) |
| `promote_ms` | `305` (`0.4%`) | `2,217` (`1.9%`) | `1,019` (`0.3%`) | `7,379` (`1.4%`) |
| **`total_ms`** | **`71,800`** | **`119,703`** | **`294,373`** | **`524,583`** |

### 3.5 Large-Repo Query & MCP Latency / RSS (`b971593`)

| Repository & Tier | `query callers` | `query callees` | `query impact` | MCP Session | MCP Peak RSS |
| :--- | ---: | ---: | ---: | ---: | ---: |
| `kubernetes` (`core`) | `0.00 s` (`5.5 MiB`) | `3.48 s` (`30.0 MiB`) | `3.53 s` (`30.0 MiB`) | `3,960.1 ms` (4 calls) | `111.6 MiB` (`114,280 KB`) |
| `kubernetes` (`custom`) | `0.00 s` (`6.4 MiB`) | `3.07 s` (`31.5 MiB`) | `3.09 s` (`31.6 MiB`) | `3,771.7 ms` (6 calls) | `112.8 MiB` (`115,500 KB`) |
| `torvalds/linux` (`core`) | `31.36 s` (`102.1 MiB`) | `9.00 s` (`73.9 MiB`) | `9.70 s` (`73.8 MiB`) | `13,339.2 ms` (4 calls) | `507.4 MiB` (`519,588 KB`) |
| `torvalds/linux` (`custom`) | `32.76 s` (`103.0 MiB`) | `10.79 s` (`74.4 MiB`) | `10.09 s` (`74.6 MiB`) | `15,551.9 ms` (6 calls) | `508.2 MiB` (`520,352 KB`) |

---

## 4. AST Parser Throughput (`parser_throughput` Criterion)

Measured on the remote Linux VM (`--warm-up-time 1 --measurement-time 2`) on `~200 KB` (`200,000`–`200,288` bytes) fixtures:

| Language | Fixture Bytes | Median Latency (`ms`) | Throughput (`MiB/s`) | Throughput (`MB/s`) |
| :--- | ---: | ---: | ---: | ---: |
| `java` | `200,164` | `103.41` | `1.85` | `1.94` |
| `rust` | `200,046` | `110.24` | `1.73` | `1.81` |
| `zig` | `200,158` | `125.06` | `1.53` | `1.60` |
| `csharp` | `200,160` | `125.49` | `1.52` | `1.60` |
| `cpp` | `200,030` | `132.17` | `1.44` | `1.51` |
| `python` | `200,032` | `135.59` | `1.41` | `1.48` |
| `javascript` | `200,284` | `139.80` | `1.37` | `1.43` |
| `typescript` | `200,288` | `139.82` | `1.37` | `1.43` |
| `powershell` | `200,124` | `143.67` | `1.33` | `1.39` |
| `c` | `200,000` | `154.96` | `1.23` | `1.29` |
| `go` | `200,070` | `156.26` | `1.22` | `1.28` |
| `php` | `200,200` | `162.50` | `1.17` | `1.23` |
| `swift` | `200,090` | `168.40` | `1.13` | `1.19` |
| `scala` | `200,232` | `177.34` | `1.08` | `1.13` |
| `bash` | `200,032` | `191.06` | `1.00` | `1.05` |
| `ruby` | `200,152` | `192.02` | `0.99` | `1.04` |
| `kotlin` | `200,032` | `1,162.75` | `0.16` | `0.17` |

*(Note: `kotlin` is an outlier at `0.16 MiB/s` due to its external scanner / GLR state transitions in the upstream `tree-sitter-kotlin` grammar.)*

---

## 5. MCP Search Speed & Accuracy + `weave callers` Accuracy

Evaluated on a pinned multi-language ground-truth corpus (Rust: `auth.rs`, `billing.rs`, `pipeline.rs`, `api.rs`; TypeScript: `routes.ts`, `billing.ts`; Python: `worker.py`, `storage.py`) covering same-file calls (`validate_order`, `applyDiscount`, `normalize_record`), unique cross-file calls (`verify_token`, `charge_card`, `chargeCard`, `persist_event`), and ambiguous overloaded calls (`validate`).

### 5.1 `weave query "callers(...)"` Accuracy & Latency

| Tier | Matched / Expected (7 queries) | Recall | Avg CLI Latency (`ms/query`) |
| :--- | ---: | ---: | ---: |
| `weave-core` (core build) | `8 / 8` (`0` FN) | `100.0%` | `7.46 ms` |
| `weave-team` (Standard) | `8 / 8` (`0` FN) | `100.0%` | `8.78 ms` |
| `weave-custom` (Custom) | `8 / 8` (`0` FN) | `100.0%` | `9.06 ms` |

### 5.2 MCP Tool Latency & Behavior Across Tiers

| Tier | Session Workload | Total Time | Avg Time / Call | Observed Behavior |
| :--- | :--- | ---: | ---: | :--- |
| `weave-core` | 5 calls (`init`, `trace_calls`, `trace_calls(precise:true)`, `find_all`, `repo_map`) | `8.21 ms` | `1.64 ms` | `weave_trace_calls` exact (`2/2` callers on `verify_token`); `weave_find_all` returns `Unknown tool` (gated behind `fts`) |
| `weave-team` | 7 calls (`+ search_semantic` x2) | `19.81 ms` | `2.83 ms` | `weave_find_all` returns `3/3` matches; `weave_search_semantic` returns `charge_card` #1 for `"credit card charge"` |
| `weave-custom` | 7 calls (`+ search_semantic` x2) | `17.97 ms` | `2.57 ms` | Identical accuracy to `team`, `2.57 ms/call` |
| `weave-custom-hygiene` | 4 calls (`init`, `trace_calls(validate, precise:false/true)`, `weave_hygiene`) | `10.13 ms` | `2.53 ms` | `validate` caller `handle_req (src/api.rs:2)` tagged `[heuristic]` |
| `weave-custom-hygiene` | 2 calls (`init`, `weave_hygiene(path: "src/pipeline.rs")`) | `6.86 ms` | `3.43 ms` | `score=1.00 rl_hygiene=1.00 archetype=minimal squiggles=0` |

---

## 6. SQLite Storage Breakdown (`dbstat` on `b971593`)

### 6.1 `torvalds/linux` (`custom`: `1.31 GiB` vs. Pre-Optimization `2.98 GiB`)

| SQLite Object | Pre-Optimization (`MiB`) | Post-Optimization (`MiB`) | Delta |
| :--- | ---: | ---: | :--- |
| `symbol_fts_content` | `890.09 MiB` | **`0.00 MiB`** | **`-890.09 MiB`** (`content=''`, `contentless_delete=1` contentless-delete FTS5) |
| `vec_chunks_vector_chunks01` + `00` + `rowids` | `585.78 MiB` | **`0.00 MiB`** | **`-585.78 MiB`** (gated behind `vector.allow_mock`) |
| `symbol_fts_data` | `357.50 MiB` | `307.02 MiB` | `-50.48 MiB` |
| `edges` | `329.50 MiB` | `222.75 MiB` | `-106.75 MiB` (capped `AMBIGUOUS_HEURISTIC`) |
| `idx_edges_natural_key` | `205.41 MiB` | `140.68 MiB` | `-64.73 MiB` |
| `nodes` | `180.38 MiB` | `180.38 MiB` | `0.00 MiB` |
| `idx_nodes_natural_key` | `111.80 MiB` | `111.80 MiB` | `0.00 MiB` |
| `idx_edges_target` + `idx_edges_source` | `148.25 MiB` | `102.15 MiB` | `-46.10 MiB` |
| `idx_nodes_repo_path` + `idx_nodes_symbol` | `96.92 MiB` | `96.92 MiB` | `0.00 MiB` |
| `unresolved_refs` + indexes | `94.80 MiB` | `97.65 MiB` (`+21.14 MiB` `name` idx) | `+2.85 MiB` |

### 6.2 `kubernetes/kubernetes` (`core`: `303.5 MiB` / `custom`: `399.2 MiB`)

| SQLite Object | `k8s` (`core`, `MiB`) | `k8s` (`custom`, `MiB`) |
| :--- | ---: | ---: |
| `edges` | `90.51 MiB` | `93.07 MiB` |
| `symbol_fts_data` + `docsize` | — | `59.79 + 3.86 MiB` |
| `idx_edges_natural_key` | `56.66 MiB` | `59.30 MiB` |
| `nodes` | `49.66 MiB` | `49.70 MiB` |
| `idx_nodes_natural_key` | `26.36 MiB` | `26.39 MiB` |
| `idx_edges_target` + `idx_edges_source` | `20.02 + 19.87 MiB` | `23.05 + 20.80 MiB` |
| `idx_nodes_repo_path` + `idx_nodes_symbol` | `14.89 + 6.95 MiB` | `15.55 + 7.04 MiB` |
| `unresolved_refs` + indexes | `7.77 + 9.06 + 1.73 MiB` | `7.77 + 9.06 MiB` |

---

## 7. Remaining Observation (Future Work)

- **FTS5 Peak RSS in `custom` (`torvalds/linux`)**: Even with `edges.spill`, `content='nodes'`, and `vec_chunks` gated, `weave-custom` still spends **`224.5 s`** (`optional_ms`, `42.8%` of wall-clock) and **`1,261.4 MiB`** peak RSS populating `symbol_fts` across `1,363,307` symbol bodies/docstrings. Streaming `symbol_fts` in smaller transaction batches (with explicit FTS5 `automerge` / `crisismerge` tuning) is the clearest remaining lever to bring `1.3M+`-symbol `custom` RSS closer to `core`'s `307.8 MiB`.

---

## 8. Per-Request Agent Token Usage (Phase 18 harness, 2026-12-18)

These numbers come from `crates/weave-graph-cli/tests/token_harness.rs`, run on the 6-vCPU Linux VM with a debug build and `--features team` (the release `weave` feature set). Token counts do not depend on the build profile. The run used the final Phase 18 code, including the 8,000-token default ceiling and the one-hop `trace_calls` default.

```bash
cargo test -p weave-graph-cli --features team --test token_harness -- --include-ignored --nocapture
```

**How it was measured**
- **Tokenizers.** Counts come from two offline BPE tokenizers, `cl100k_base` and `o200k_base` (`tiktoken-rs`, dev-dependency only). No offline tokenizer matches Claude's, so treat both as proxies.
- **Tasks.** Each task is one function or method whose name is unique in its corpus, picked evenly across files.
- **"Without weave" baselines.**
  - "Read one function" means reading the whole file.
  - "Who calls it" means `grep -rn <name>` output (one-hop, lexical mentions).
  - "Orient on it" means both of those.
- **"With weave" equivalents.**
  - "Read one function" is `weave_file_api` plus a read of only the symbol's span.
  - "Who calls it" is `weave_trace_calls`, measured at its default depth 1 and at depth 2.
  - "Orient on it" is `weave_explore`.
- **Percentages.** "Fewer tokens" is `1 − ratio`, where the ratio is the median across tasks of (weave tokens ÷ baseline tokens), computed per task.
- **Not counted.** File reads are raw text; the line-number prefixes an agent's file-read tool adds are excluded.

### 8.1 Tokens per Task (median, cl100k / o200k)

| Corpus | Task | Without weave (calls) | With weave (calls) | Median weave / without | Fewer tokens |
| :--- | :--- | ---: | ---: | ---: | ---: |
| This workspace's `crates/` (40 tasks) | Read one function | `3126 / 3147` (1) | `832 / 832` (2) | `0.24` | `76%` |
| | Who calls it, depth 1 (default) | `106 / 109` (1) | `145 / 150` (1) | `0.92` | `8%` |
| | Who calls it, depth 2 | `106 / 109` (1) | `562 / 594` (1) | `3.52` | `−252%` (3.5× more) |
| | Orient on it | `3812 / 3836` (2) | `1843 / 1890` (1) | `0.47` | `53%` |
| Parse fixtures, one small file per language (18 tasks) | Read one function | `57 / 60` (1) | `108 / 110` (2) | `1.53` | `−53%` (1.5× more) |
| | Who calls it (either depth) | `26 / 26` (1) | `28 / 28` (1) | `1.13` | `−13%` |
| | Orient on it | `120 / 120` (2) | `196 / 196` (1) | `1.77` | `−77%` |

**Median `weave_impact_radius` response (callers):** `390` cl100k tokens on the workspace, `14` on the fixtures.

**Paid on every request** (the client's prompt cache discounts it): the `initialize` `instructions` text is `128` cl100k / `129` o200k tokens, and the `tools/list` definitions are `1,064` cl100k / `1,106` o200k. Together that is about `1.2k` tokens. Before the Phase 18 tool changes (before `weave_working_tree_impact`, the `docs`, `focus`, `direction` and `offset` arguments, and the small-file hint) the same two items were `109` and `923`. The harness fails if `tools/list` exceeds `2,000` or `instructions` exceeds `200` tokens.

**Findings**
- **Real source files:** signatures plus a span read use about a quarter of the tokens of a full-file read (`76%` fewer), and `weave_explore` replaces two calls with one at about half the tokens (`53%` fewer). For scale, the two medians differ by about `2.3k` tokens for one function read, against the roughly `1.2k` fixed cost above.
- **Tiny files:** reading the whole file is cheaper than any weave call (`1.1×` to `1.8×` more tokens through weave). The `instructions` text now tells agents so.
- **"Who calls it":** at the default one hop, `weave_trace_calls` is about `8%` smaller than a lexical `grep` and carries call-resolved edges rather than text matches. Two hops return `3.5×` the tokens of the `grep`; it carries more information (transitive), but it is not the smaller answer, which is why the default is one hop.

**Limitations.**
- The two corpora are this repository (40 tasks) and one small file per language (18 tasks), on one machine.
- The baselines are idealized: a real agent's `grep` and file reads add line numbers and context, and an agent may read more than one file.
- Both tokenizers are proxies for the model's own.
- The workspace corpus grows as the repository does, so a rerun will not reproduce these exact medians; the fixture corpus is fixed.
- The numbers measure response size, not whether an agent answers correctly (see the evaluation plan, P18.13–P18.19).

### 8.2 Token-Estimate Accuracy (`max_tokens` budgets)

The table compares each estimator against the larger of the two BPE counts, over every measured text (282 workspace samples).

| Estimator | Upper bound in | Median estimate / BPE | Min | Max |
| :--- | ---: | ---: | ---: | ---: |
| Whitespace words (the previous `estimate_tokens`) | `0/282` | `0.24` | `0.09` | `0.69` |
| `bytes / 4` | `47/282` | `0.88` | `0.72` | `1.38` |
| `bytes / 3` | `279/282` | `1.17` | `0.95` | `1.84` |
| **2.5 bytes + 1 per line (shipped `estimate_tokens`)** | `282/282` | `1.45` | `1.22` | `2.34` |

On the fixtures (128 samples) the shipped estimate was also an upper bound in `128/128` (median `1.50`, min `1.02`). The harness asserts this on every run. The previous whitespace count was below both BPE counts in every sample, so a `max_tokens: N` budget used to return about `4×N` real tokens at the median; now a budget is not exceeded in real tokens, at the cost of shedding about `1.5×` more than strictly needed at the median.

---

## 9. Multi-Repo Federation: `weave link` Performance (2026-12-18)

This section measures the `federation` feature (`weave link`, `query-federated`, `report-federated`, `check-contracts`) on a real multi-service project: [`spring-petclinic-microservices`](https://github.com/spring-petclinic/spring-petclinic-microservices) at commit `68549f1` (2026-12-16). Each of its eight Java services was copied into its own directory with its own `.weave/`, indexed, and linked pairwise, which is the layout `weave init --mode multiple` is for.

```bash
cargo build --release -p weave-graph-cli --features team
QUERY_SYMBOL='CustomersServiceClient::getOwner' \
DRIFT_FILE=src/main/java/org/springframework/samples/petclinic/visits/DriftProbe.java \
DRIFT_BODY='package org.springframework.samples.petclinic.visits; public class DriftProbe { public String probe() { return null; } }' \
RUNS=5 scripts/bench_federation.sh <the eight spring-petclinic-*-service/gateway/server directories>
```

**Conditions.** Release `weave` (`--features team`, the shipped feature set) built from the Phase 18 working tree. Linux 6.8, 6 vCPU, GNU `time` for wall-clock and peak RSS. The host is shared with other workloads: load average was `6.03` at the start of run 1 and `4.95` at the start of run 2 on 6 cores, so every absolute time below is inflated and noisy. Repeatable steps are medians of 5.

### 9.1 Each Service as Its Own Repo (cold index, run 1)

| Service (own repo) | Source files | Symbols | Cold index (ms) | Peak RSS (MiB) | `graph.db` (KiB) |
| :--- | ---: | ---: | ---: | ---: | ---: |
| `api-gateway` | 70 | 4,703 | 808 | 22 | 3,480 |
| `customers-service` | 25 | 129 | 122 | 11 | 272 |
| `genai-service` | 19 | 107 | 225 | 12 | 928 |
| `vets-service` | 17 | 86 | 112 | 11 | 212 |
| `visits-service` | 14 | 81 | 120 | 11 | 212 |
| `config-server` | 6 | 22 | 115 | 9 | 156 |
| `discovery-server` | 4 | 20 | 78 | 8 | 148 |
| `admin-server` | 4 | 26 | 77 | 8 | 148 |

Symbol counts are derived from the composite node counts in §9.2 (the gateway's `4,703` also matches `weave status`). The gateway dominates because it bundles front-end JavaScript libraries alongside its `18` Java files.

### 9.2 `weave link` per Pair

All 28 pairs of the 8 services were linked. Representative pairs (all pairs are in the script's output):

| Pair | Composite nodes | Repo-local edges | Cross-repo edges | Cycles | Link, run 1 / run 2 (ms) | Peak RSS (MiB) | Federated db (KiB) |
| :--- | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| `api-gateway` + `customers-service` | 4,832 | 164 | 18 | 1 | 1,985 / 2,164 | 21 | 2,500 |
| `api-gateway` + `genai-service` | 4,810 | 83 | 38 | 0 | 2,299 / 1,762 | 20 | 2,860 |
| `api-gateway` + `vets-service` | 4,789 | 92 | 0 | 0 | 2,028 / 2,431 | 21 | 2,460 |
| `customers-service` + `vets-service` | 215 | 110 | 2 | 1 | 529 / 583 | 10 | 252 |
| `customers-service` + `genai-service` | 236 | 101 | 3 | 1 | 725 / 788 | 13 | 616 |
| `vets-service` + `visits-service` | 167 | 35 | 0 | 0 | 448 / 353 | 11 | 216 |
| `genai-service` + `visits-service` | 188 | 26 | 2 | 0 | 466 / 490 | 12 | 480 |
| `config-server` + `discovery-server` | 42 | 0 | 0 | 0 | 417 / 378 | 9 | 156 |

| Across all 28 pairs | Run 1 | Run 2 |
| :--- | ---: | ---: |
| Total link time, all pairs back to back | `27.0 s` | `23.2 s` |
| Median pair | `453 ms` | `445 ms` |
| Fastest / slowest pair | `267 ms` / `4,127 ms` | `240 ms` / `2,431 ms` |
| 7 pairs that include `api-gateway`: median (range) | `2,299 ms` (`1,985`–`4,127`) | `2,035 ms` (`1,739`–`2,431`) |
| The other 21 pairs: median (range) | `417 ms` (`267`–`725`) | `410 ms` (`240`–`788`) |
| Peak RSS, any pair | `21 MiB` | `21 MiB` |

- **Memory is small.** No pair exceeded `21 MiB` peak RSS. Each pair writes a federated database of `156` KiB to `2.8` MiB into both repos' `.weave/federation/`.
- **Time follows source size.** Pairs without the gateway take roughly `0.3`–`0.8 s`; pairs with it take roughly `1.7`–`2.4 s`. The `4,127 ms` result in run 1 (`api-gateway` + `discovery-server`) did not repeat: the same pair took `1,888 ms` in run 2, so it is host noise.
- **Linking costs about twice the indexing it builds on.** Across the 28 pairs (run 1), link time was `1.35`–`4.66×` the sum of the two repos' cold index times, median `1.92×`. This matches how `crates/weave-graph-cli/src/federation.rs` works: `weave link` loads both `graph.db` files and then re-parses both repos' raw source (`parse_all`) to retry unresolved references against the other repo, then writes the composite graph into both repos.
- **Cross-repo edges are name matches, not HTTP calls.** The services talk over REST, so the edges found (`gateway`+`customers` `18`, `gateway`+`genai` `38`, `gateway`+`visits` `7`, `config-server`+`genai` `8`, a few `2`–`3`) come from short-name resolution against same-named classes and methods. Read them as "names that collide or are shared", not as service dependencies.
- **Cycle counts include cycles inside one repo.** `customers-service` reports `1` cycle in every pair it is in, even with `0` cross-repo edges, because the cycle is inside that service.

### 9.3 Linking Does Not Run Incrementally

After adding one new file to `visits-service`, an incremental index of that repo took `87` ms (run 1) and `127` ms (run 2), but relinking it with `genai-service` took `452` ms and `374` ms, the same order as the first link (`466` ms and `490` ms). So today a one-file edit costs a full re-parse and re-compose per linked partner.

For `N` repos linked pairwise that is `N(N-1)/2` links: `28` pairs here, `23`–`27` s in total. After editing one service, refreshing its links means `N-1` relinks (`7` here).

### 9.4 Federated Reads and Contract Checks

Measured on the `api-gateway` + `customers-service` pair; times include process start.

| Step | Run 1 (ms) | Run 2 (ms) | Peak RSS (MiB) |
| :--- | ---: | ---: | ---: |
| `query-federated "callers(CustomersServiceClient::getOwner)"` | `18` | `17` | `6` |
| `query-federated "impact(CustomersServiceClient::getOwner)"` | `29` | `28` | `7` |
| `report-federated` | `53` | `48` | `10` |
| `check-contracts`, no drift (consumer `api-gateway`, 7 linked providers) | `196` | `171` | `12` |
| `check-contracts --diff`, drift in `visits-service` (consumer `genai-service`) | `297` | `305` | `17` |

- **Reads are cheap.** Federated queries and the canvas report answer in tens of milliseconds because they read the persisted composite graph and never re-parse.
- **`check-contracts` re-parses each linked provider**, so it scales with the providers' source size, not with the consumer's.
- **Drift detection was verified, not assumed.** After adding a new public class to `visits-service`, `check-contracts --diff` from `genai-service` reported `+ ADDED: class DriftProbe` and `+ ADDED: method DriftProbe::probe`. The exit code is `0` under the default `staleness_policy = "warn"` and `1` under `"strict"`.

### 9.5 Limitations

- **Small corpus.** The services have `4`–`70` files and `20`–`4,703` symbols. Link time at larger sizes (hundreds of thousands of symbols per repo) is not measured here, and the `~2×` ratio is observed only in this range.
- **Two runs on a loaded shared host.** Total link time differed by `14%` between runs, and the largest single-pair difference was `2.2×`. Treat each figure as an order of magnitude, not a precise benchmark.
- **Java only**, one project, one machine, one binary.
- **Cross-repo edge counts reflect naming**, as explained above, not real service coupling.
- **Symbol counts per service are derived**, not read from `weave status`, except for the gateway.

---

## 10. Independent Ground-Truth Evaluations (P18.13–P18.18, 2026-12-18)

Each evaluation below uses ground truth the code under test cannot influence, states its sample size, and names the command that reproduces it, per the rules in the evaluation plan (`docs/impl.md` §18). The gaps they found are reported as found, not fixed here; their root causes were identified later and are tracked as Phase 19 (`docs/impl.md` §19, baseline in §11 below).

### 10.1 Call-Graph Accuracy Against Compiler-Precise Edges (P18.13)

```bash
rustup component add rust-analyzer
cargo test -p weave-graph-cli --features federation --test call_graph_accuracy -- --ignored --nocapture
```

Ground truth comes from `rust-analyzer scip crates/weave-graph-core`, decoded independently of weave's own edge resolution. SCIP has no "this is a call" role bit and this project's minimal decoder doesn't read `SymbolInformation.kind` either (guessing its protobuf enum ordinals without the spec in hand risked a silently wrong filter), so `extract_precise_edges`'s existing `"CALLS_EXACT"` label is really "a precise symbol reference" — it also matches type, field and import references, not only calls. Two ground-truth scopes are reported: that label as-is (`all precise references`), and the same set narrowed to targets that are themselves functions or methods using weave's own node *kind* classification (`callable targets only`) — a different, much simpler capability than the edge resolution under test.

| Edge set | Ground-truth scope | Predicted | Ground truth | Matched | Precision | Recall |
| :--- | :--- | ---: | ---: | ---: | ---: | ---: |
| All weave edges (exact + heuristic) | all precise references | 306 | 1138 | 91 | 0.30 | 0.08 |
| All weave edges (exact + heuristic) | callable targets only | 306 | 135 | 85 | 0.28 | 0.63 |
| Exact-confidence weave edges only | all precise references | 182 | 1138 | 77 | 0.42 | 0.07 |
| Exact-confidence weave edges only | callable targets only | 182 | 135 | 71 | 0.39 | 0.53 |

**Limitations**: pairs compare short (unqualified) symbol names, so two methods of the same name on different types are indistinguishable on both sides; one crate (`weave-graph-core`), one corpus; the "all precise references" recall (0.07–0.08) looks much worse than it is because most of that ground truth isn't calls at all — the "callable targets only" row (recall 0.53–0.63) is the fairer read.

### 10.2 Phantom-Symbol Check: False Positives and Recall (P18.14)

```bash
cargo build --release -p weave-graph-cli --features federation
scripts/eval_phantom_symbols.sh crates/weave-graph-cli/src
```

False-positive rate: `weave verify` run over every file of a real, unmodified corpus (`weave-graph-cli/src`, 1,203 indexed symbols). On compiling code every "unresolved reference" finding is a false positive for "this symbol doesn't exist" by definition — the code compiles.

| Metric | Value |
| :--- | ---: |
| Indexed symbols | 1203 |
| `phantom_symbols` findings on clean code (all false positives) | 2526 |

Recall: six real, already-existing call sites in `blast.rs` were mutated one at a time (identifier → nonexistent / near-miss / wrong-module-path), `weave verify --file` was run, and the mutation was reverted.

| Class | Recall |
| :--- | ---: |
| nonexistent | 1/2 |
| near_miss | 1/2 |
| wrong_module_path | 2/2 |

**Finding, not fixed here**: two mutations were not flagged at all — `capped_list` → `capped_list_zzz_missing` (nonexistent) and `capped_list` → `caped_list` (near-miss, one letter dropped). **Root cause (found in Phase 19, replacing an earlier "too lenient toward near-matches" guess)**: both mutated call sites are arguments of `format!(...)` (`blast.rs`, the changed-files line and the folded-module line). The Rust extractor records no calls inside macro arguments, so neither name ever reached the phantom check (P19.2, GRAPH-02).

**Limitations**: n=2 mutations per class, one file, one language (Rust); the false-positive baseline is one corpus, not a representative sample across languages.

### 10.3 Test-Selection Recall for Blast (P18.15)

```bash
cargo test -p weave-graph-cli --test test_selection_recall -- --ignored --nocapture
```

Five small, real mutations were applied one at a time to `weave-graph-core` (each in a function this session wrote tests for), each committed as a clean baseline then left uncommitted. `weave_working_tree_impact`'s `candidate_tests` is the prediction; a real `cargo test` run after the same mutation is the ground truth.

| File | Real failing tests | Predicted candidates | Matched |
| :--- | ---: | ---: | ---: |
| `changes.rs` (test-path matcher) | 1 | 0 | 0 |
| `doc_comment.rs` (sentence stops) | 1 | 2 | 0 |
| `doc_comment.rs` (summary cap) | 2 | 0 | 0 |
| `csr.rs` (hop count) | 3 | 3 | 3 |
| `doc_comment.rs` (comment-run stop) | 2 | 2 | 0 |

Overall recall: 3/9 (0.33).

**Finding, not fixed here**: the `csr.rs` row reached perfect recall, proving the mechanism works end to end. **Root cause of the misses (found in Phase 19; the earlier "only one of several same-file callers resolved" diagnosis was wrong)**: the failing tests reach the mutated code only through calls inside assertion macros — `assert_eq!(summary(...), ...)` in `doc_comment/tests.rs` and `assert!(is_test_path(...))` in `changes/tests.rs`. The Rust extractor records no calls inside macro arguments, so those tests have no caller edge at all. This also explains the `changes.rs` row, previously left unexplained (P19.2, GRAPH-02).

**Limitations**: one crate, five hand-picked (not random or adversarial) mutations; "recall" here means the predicted set as a whole, not per-mutation.

### 10.4 Answer Sufficiency Without an LLM Judge (P18.16)

```bash
cargo test -p weave-graph-cli --test answer_sufficiency
```

Runs in normal CI: fast, deterministic, no LLM, no process spawning beyond the `weave` binary. For every uniquely-named function in the parse fixtures (18 symbols), ground truth is re-derived independently of weave's own fields: the literal declaration line read from disk (never `Node.signature`), and a lexical `name(` scan of the corpus (never weave's own edges).

| Question | Answerable from tool output alone |
| :--- | ---: |
| Signature matches the real declaration line | 18/18 |
| Caller presence matches a lexical scan of the rest of the corpus | 13/18 |
| Callee presence matches a lexical scan of the function body | 9/18 |

**Limitation**: caller/callee ground truth is a lexical `name(` scan, not a parser — it both over- and under-counts relative to true call sites, so the 13/18 and 9/18 figures are noisy proxies, not a precision/recall claim. The clean 18/18 on signatures is more load-bearing: it confirms the extractor's `signature` field is a faithful transcription of the real declaration on this corpus.

### 10.5 Hunk-vs-File Blast Shrink Over Real History (P18.18)

```bash
# needs a full git clone (history), not the bare working copy
cargo build --release -p weave-graph-cli --features team
scripts/eval_blast_history.sh <path-to-a-full-clone-of-this-repo> 15
```

For each of the last 15 non-merge commits touching `crates/` in this repository's own history, the commit was checked out into a `git worktree`, indexed at that exact commit (enabling hunk precision), and `weave blast --base <parent>` was run twice: once as indexed, once with `.weave/last_indexed_sha` corrupted (forcing the pre-Phase-18 file-level fallback) — same repo, same diff, only the precision mode differs.

| Metric | Value |
| :--- | ---: |
| Commits sampled | 15 |
| Hunk-precision impacted symbols, summed | 5,626 |
| File-level impacted symbols, summed | 15,913 |
| Overall reduction | 65% |
| Commits where hunk ≤ file held | 15/15 |
| Commits that actually reached hunk precision (rest fell back to file-level) | 14/15 |

Per-commit reduction ranged from 29% to 93%. The one commit that fell back to file-level still satisfied hunk ≤ file (both runs reported "file"), so the size invariant held on every sampled commit, not just the ones that reached hunk mode.

**Limitations**: 15 commits from one repository's history, one evaluator run (no repeats, unlike §9); "hunk ≤ file" is a structural invariant checked here, not an accuracy claim about which symbols are truly impacted.

### 10.6 Agent-Adoption Protocol (P18.17) — Built, Not Run

```bash
export ANTHROPIC_API_KEY=...
weave index --path <repo>
scripts/eval_agent_adoption.py --repo <repo> --model <model-id> --dry-run   # review first, no cost
scripts/eval_agent_adoption.py --repo <repo> --model <model-id> --yes      # real, billed calls
```

`scripts/eval_agent_adoption.py` runs a small fixed set of real coding tasks twice against a real model — once with the weave MCP tools available, once with only a plain `read_file` tool — over several repeats, and reports pass rate, median API-reported input tokens, median tool calls, and the weave-tool share, per task and variant.

This evaluation was **not run**: every call it makes is a real, billed request to the Anthropic API, and the user explicitly chose to have the script built and reviewed rather than executed. What was verified at zero cost:

- The script's own `WeaveMcp` client was run for real against `weave serve --mcp` on an indexed checkout of this repository: it discovered all 10 tools the `team` build exposes and correctly called `weave_file_api` and `weave_trace_calls`.
- The three worked-example tasks' expected answers were checked against real tool output from that same run (not merely asserted): the `edge_confidence` signature task matched verbatim; the original caller-lookup task was replaced after discovering, live, that `weave_trace_calls` only surfaced a same-crate test caller of `touched_by_ranges` and missed its real cross-crate caller in `blast.rs` — a third genuine call-graph gap, alongside the ones in §10.2 and §10.3, not fixed here. Root cause (Phase 19): `blast.rs` imports it with `use weave_graph_core::changes::{…}`, and Rust imports from a sibling workspace crate are treated as external, so the call is recorded as unresolved with no edge (P19.1, GRAPH-01). The replacement task (`strip_markers` → `doc_summary_above`, a same-file call) resolves cleanly.
- `--dry-run` prints the task list and a worst-case API-call count with no network access, so a maintainer can review exactly what would run and roughly what it would cost before spending anything.

**Limitations**: a worked example of three tasks against this repository, not a general benchmark; "pass" is a literal substring match against an author-asserted expected answer, not independently re-derived (the other P18 evaluations use independent ground truth — this one is inherently about the model's behavior, which has no independent ground truth to check against); never run in CI, by design.

## 11. Phase 19 Baseline (2026-12-18)

Measured before any Phase 19 change; the Phase 19 exit gate (`docs/impl.md` §19, P19.16) compares against these numbers. Same VM as above, which is shared with other projects: every timing here is a single run with load not recorded, so treat it as indicative only. Issue IDs refer to `docs/issues.md`.

### 11.1 This Repository's Own Index

```bash
cargo build --release -p weave-graph-cli --features team
weave init --mode single && weave index        # in a checkout of 5abd851
python3 -c "import sqlite3; c = sqlite3.connect('.weave/graph.db'); \
  print(c.execute('SELECT name, SUM(pgsize) FROM dbstat GROUP BY name ORDER BY 2 DESC LIMIT 8').fetchall())"
```

| Measurement | Value |
| :--- | ---: |
| `.weave/graph.db`, full index as built | `43,802,624` B (`41.77 MiB`) |
| `nodes` / `edges` / `unresolved_refs` rows | `4,088` / `21,869` / `6,590` |
| `symbol_fts_data` | `25,251,840` B (`24.08 MiB`, 58% of the file) |
| `nodes` table | `4,743,168` B (`4.52 MiB`) |
| Free pages after the full index | `2,128` of `10,694` (19.9%) |
| After `VACUUM` | `33.13 MiB` (−21%) |
| After FTS5 `optimize` + `VACUUM` | `33.08 MiB` (no further gain) |
| Stored signature bytes, all nodes | `4,302,534` |
| … of which three `coverage.json` key nodes | `4,067,105` (94.5%; largest `3,090,578` characters) |
| Same tree re-indexed without `coverage.json` | `6.55 MiB` DB, `4,065` nodes, `233,681` signature bytes, `symbol_fts_data` `1,134,592` B |
| Index time / peak RSS of that re-index | `1.56 s` / `51,200 KB` (`/usr/bin/time`, single run) |

`coverage.json` is a tracked, generated llvm-cov report (REPO-01). It inflates the index because JSON keys store their whole value as the signature (PERF-G17) and every nested key re-indexes its subtree as FTS `body` (PERF-G18).

### 11.2 Shipped Release Archives and Grammar Sizes

```bash
gh release download v1.0.1 -p 'weave-v1.0.1-x86_64-unknown-linux-gnu.tar.gz' -p 'weave-custom-v1.0.1-x86_64-unknown-linux-gnu.tar.gz'
tar xzf <archive> && stat -c %s weave        # macOS: stat -f %z
```

| Published `v1.0.1` (`x86_64-unknown-linux-gnu`) | Archive | Unpacked binary |
| :--- | ---: | ---: |
| `weave` (`team`, Cargo defaults on) | `6,127,551` B | `46,674,280` B (`44.51 MiB`) |
| `weave-custom` (`custom`, Cargo defaults on) | `6,348,495` B | `47,135,176` B (`44.95 MiB`) |

Both are inside plan §7's `< 50 MiB` extended target. CI's `artifact-sizes` report (run `50279582013`, `rustc 1.100.1`) measured `core` `13,584,680` B, `fts` `13,622,952` B, `vector` `13,738,344` B, `slm` `13,691,624` B and `lang-extended` `46,115,208` B; only `core` is gated (`<= 15,728,640` B), so nothing gates what ships (RELEASE-02).

Grammar sizes are code + data from `size -t` on each compiled `libtree-sitter-*.a` in a release build's `target/release/build/` — an upper bound on what LTO links, not an exact per-grammar share of the binary. 28 grammar libraries were located; together they are `39.19 MiB`:

| Grammar | Code + data | Tier |
| :--- | ---: | :--- |
| C# | `5.06 MiB` | `lang-extended` |
| Scala | `3.71 MiB` | `lang-extended` |
| Haskell | `3.62 MiB` | `lang-extended` |
| Swift | `3.50 MiB` | `lang-extended` |
| Kotlin | `3.25 MiB` | `lang-extended` |
| C++ | `3.25 MiB` | core |
| TypeScript (incl. TSX) | `2.71 MiB` | core |
| SQL | `2.32 MiB` | `lang-extended` |
| Ruby | `1.99 MiB` | `lang-extended` |
| PHP | `1.94 MiB` | `lang-extended` |

The eight core grammars total `9.02 MiB` and the `lang-extended` ones `30.17 MiB`, consistent with CI's measured `lang-extended` − `core` binary difference of `31.02 MiB`.

### 11.3 Unresolved References (Input to the Phantom Check)

From the re-index in §11.1 (`unresolved_refs` table): `6,625` rows, `6,566` of them from `.rs` files. The most frequent Rust names are `map` (172), `new` (165), `to_string` (154), `iter` (142), `collect` (135), `path` (133), `Some` (131), `unwrap` (130), `join` (111), `clone` (104), `Storage` (84), `Path` (84), `filter` (77), `Ok` (76) and `len` (70) — mostly standard-library methods no type-free resolver can judge (GRAPH-03). `508` Rust rows name a symbol that does exist in the graph; that count mixes sibling-crate imports blocked as external (confirmed: `touched_by_ranges`, `Hunks` and `is_test_path` in `blast.rs`, and `Storage`; GRAPH-01) with member calls past the heuristic-candidate cap, and the two were not separated. No non-test source reads a dependency manifest (`Cargo.toml`, `package.json`, `pyproject.toml`), despite the phantom finding's message.

### 11.4 Limitations

One repository's own index, one VM, single runs with load not recorded. The grammar table is static-library size, not linked size. The `508` figure above is an upper bound on GRAPH-01's reach, not a measurement of it.

## 12. Phase 19 Fix Verification (2026-12-19)

P19.1–P19.7 (call-graph accuracy and index footprint) were built and verified; the exit gate (P19.16) re-runs the Phase 18 evaluations each fix targeted. Numbers below are before (§10/§11, 2026-12-18) vs. after (same commands, same VM, 2026-12-19) on the identical corpus. `cargo fmt --check`, `cargo clippy --all-targets` (default and `--all-features`) and the full test suite (both configs) all pass; new regression tests cover each fix directly (`resolve/tests.rs`, `extract/rust/tests.rs`, `verify/tests.rs`, `query_vm/tests.rs`, `index/tests.rs`).

### 12.1 What Changed

- **P19.1 — Sibling workspace-crate imports resolve as internal**: `crate_root_matches` (`resolve.rs`) additionally treats a candidate's file as matching a `use`'s root segment when the path component right before `/src/` equals that segment, hyphens read as underscores — generic over any Cargo-style crate layout, not hardcoded to this repository's own crate names.
- **P19.2 — Calls inside macro arguments are recorded**: `record_macro_token_calls` (`extract/rust.rs`) walks a macro's token tree; an `identifier` token immediately followed by a `token_tree` sibling is call-shaped and recorded as a heuristic free call, for every macro (not a fixed list), recursing into nested groups.
- **P19.3 — Phantom check separates noise from real findings**: a 90-entry Rust std/prelude allowlist (`RUST_STD_PRELUDE`, `verify.rs`) is excluded from `phantom_symbols` findings on Rust files as a recognized non-issue; the finding message no longer claims an unchecked "declared dependencies" check.
- **P19.4 — Bounded signatures**: `extract/util.rs`'s `collapse_and_cap` bounds every grammar-based extractor's signature at 2,000 characters.
- **P19.5 — Bounded/skipped FTS text for data files**: `index.rs` skips FTS `body` entirely for JSON/YAML/TOML/properties nodes and caps any other body at 4,000 characters; the four query-VM data-file extractors (JSON, YAML, TOML, properties) now share `first_line_capped` (`extract/util.rs`) instead of each building an unbounded first-line signature independently — this, not the generic extractor path, is what the measured 3 MB-signature case actually went through.
- **P19.6 — Opt-in rebuild compaction**: `SqliteStorage::compact()` (`VACUUM`) runs on the rebuild file before promotion only when `WEAVE_COMPACT_REBUILD=1` is set — off by default, since the added index time on a large repository hasn't been measured and the plan calls for that measurement before enabling it.
- **P19.7 — `coverage.json` untracked**: removed from the index (`git rm --cached`), added to `.gitignore`; history unchanged.

### 12.2 Self-Index, Before vs. After

Same command as §11.1 (`weave init --mode single && weave index`), same working tree — `coverage.json` is still physically present (untracked, not deleted) to verify the fix neutralizes it rather than merely hiding it from the corpus.

| Measurement | Before (§11.1) | After |
| :--- | ---: | ---: |
| `.weave/graph.db` | `41.77 MiB` | `7.01 MiB` (`-83%`) |
| Max stored signature, any node | `3,090,578` characters | `366` bytes |
| `symbol_fts_data` | `24.08 MiB` | `1.06 MiB` |
| Nodes | `4,088` | `4,123` |

### 12.3 P18.14 — Phantom-Symbol Check, Before vs. After

```bash
cargo build --release -p weave-graph-cli --features federation
scripts/eval_phantom_symbols.sh crates/weave-graph-cli/src
```

| Metric | Before (§10.2) | After |
| :--- | ---: | ---: |
| False positives on clean code (1,203–1,207 indexed symbols) | `2,526` | `1,915` (`-24%`) |
| Recall: nonexistent | `1/2` | `2/2` |
| Recall: near_miss | `1/2` | `2/2` |
| Recall: wrong_module_path | `2/2` | `2/2` |
| **Overall recall** | `4/6` | `6/6` |

Both mutations §10.2 found unflagged (`capped_list` → `capped_list_zzz_missing`, `capped_list` → `caped_list`) are now caught: both call sites are inside a `format!(...)` argument (P19.2 made them visible to begin with). The false-positive drop is the P19.3 prelude allowlist.

### 12.4 P18.15 — Test-Selection Recall, Before vs. After

```bash
cargo test -p weave-graph-cli --test test_selection_recall -- --ignored --nocapture
```

| File (mutation) | Real failing | Before: predicted / matched | After: predicted / matched |
| :--- | ---: | :--- | :--- |
| `changes.rs` (test-path matcher) | 1 | 0 / 0 | 1 / 1 |
| `doc_comment.rs` (sentence stops) | 1 | 2 / 0 | 5 / 1 |
| `doc_comment.rs` (summary cap) | 2 | 0 / 0 | 0 / 0 |
| `csr.rs` (hop count) | 3 | 3 / 3 | 6 / 3 |
| `doc_comment.rs` (comment-run stop) | 2 | 2 / 0 | 7 / 2 |

**Overall recall: 3/9 (0.33) → 7/9 (0.78).** Four of five rows went from a full or partial miss to a full match — the calls inside `assert!`/`assert_eq!` arguments that hid every one of these tests from the resolver (P19.2) were the dominant cause, confirming (not merely correcting) the P19.2 diagnosis in §10.3.

**The "summary cap" row is still 0/0, for a different, newly-found reason — not the one `docs/impl.md`/§10.3 first gave.** Checked live against the rebuilt index: `weave query "callers(summary)"` correctly lists both `doc_comment/tests.rs:34` and `:55` as callers, so the call graph is not at fault here. This mutation changes `const SUMMARY_CHARS: usize = 160;`, a top-level `const` item — and the Rust extractor (`extract/rust.rs`) never indexes `const_item` nodes as symbols at all. `weave_working_tree_impact`'s "innermost symbol overlapping the hunk" step has no symbol to find, so `candidate_tests` is correctly empty for this specific hunk. This is registered as **GRAPH-04** (`issues.md`), scoped out of Phase 19 (indexing top-level constants is a new extraction feature, not a resolution fix), and `test_selection_recall.rs`'s own printed finding text was corrected to say this instead of repeating the earlier, disproven "same-file multi-caller" guess.

### 12.5 P18.13 and P18.16 — Checked for Regressions

```bash
cargo test -p weave-graph-cli --features federation --test call_graph_accuracy -- --ignored --nocapture
cargo test -p weave-graph-cli --test answer_sufficiency -- --nocapture
```

| Metric | Before | After |
| :--- | ---: | ---: |
| P18.13 recall, all edges, callable targets only | `0.63` | `0.94` |
| P18.13 recall, exact-confidence only, callable targets only | `0.53` | `0.83` |
| P18.16 signature / caller / callee agreement | `18/18` / `13/18` / `9/18` | unchanged |

P18.13 indexes only `weave-graph-core`'s own source against `rust-analyzer scip` ground truth — a single-crate target, so this improvement is attributable to P19.2 (that crate's own tests and code use `format!`/`assert_eq!` throughout), not P19.1. P18.16 is unchanged, as expected: its fixture corpus (`weave-graph-parse/tests/fixtures/`) is one small file per language with no macro-heavy or cross-crate scenarios for P19.1/P19.2 to affect.

### 12.6 Not Re-Run (superseded)

P18.18 was first left unmeasured here (no fresh full clone was available). It was re-run afterwards; see §12.9.

### 12.7 Limitations

Single runs, one VM shared with other load, not re-measured for variance. P18.14/P18.15's own n (6 and 9) are unchanged and still small. GRAPH-04 was found by investigating a result, not by a planned check, and the gap was wider than the one item it named: see §12.8 for what was fixed and what was found open.

### 12.8 GRAPH-04 — Rust `const`/`static` Indexed, P18.15 Re-Run (2026-12-20)

`const_item` and `static_item` now index as `SymbolKind::Constant` (`"constant"`) in `extract/rust.rs`, at module scope and inside `impl` blocks. Same command as §12.4, same five mutations:

| File (mutation) | Real failing | Predicted / matched, after GRAPH-04 |
| :--- | ---: | :--- |
| `changes.rs` (test-path matcher) | 1 | 1 / 1 |
| `doc_comment.rs` (sentence stops) | 1 | 5 / 1 |
| `doc_comment.rs` (summary cap, a `const`) | 2 | 5 / 2 |
| `csr.rs` (hop count) | 3 | 6 / 3 |
| `doc_comment.rs` (comment-run stop) | 2 | 7 / 2 |

**Overall recall: 3/9 (0.33) → 7/9 (0.78) → 9/9 (1.00).** The summary-cap row, 0/0 in §12.4, now predicts 5 candidates and matches both real failures. This is recall only: the candidate lists are 5 to 7 long for 1 to 3 real failures, so precision is not high and was not measured here. n is still 9, from five hand-picked mutations in one crate.

**Still open, found while checking for the same gap (GRAPH-05).** A probe file indexed with the release binary returned only `struct` and `function` nodes for a file that also declared an `enum`, a `trait`, a `type` alias, a `union` and a `macro_rules!`. The extractor's `walk` has match arms for modules, structs, impls, functions, `use` and now consts/statics, and nothing else, so a hunk that touches only one of those other items has no symbol to match, the same way the `const` did. Not fixed: indexing them changes node counts, exported-contract hashes and the footprint figures above, so it needs its own measurement.

### 12.9 P18.18 — Hunk-vs-File Shrink, Re-Run (2026-12-20)

Run on a fresh full clone of `feature/tokenOpt` at `5f818f9`, so the history includes Phase 19. The binary was built from that same commit, before the GRAPH-04 change.

```bash
cargo build --release -p weave-graph-cli --features team --bin weave
WEAVE_BIN=target/release/weave scripts/eval_blast_history.sh . 15
```

| Commit | Hunk impacted | File impacted | Shrink |
| :--- | ---: | ---: | ---: |
| `5f818f924` | 6 | 959 | 99% |
| `41f24d497` | 259 | 2,323 | 89% |
| `eddeae335` | 126 | 126 | 0% |
| `49ccacd12` | 7 | 798 | 99% |
| `5abd85131` | 32 | 148 | 78% |
| `fb88ff8f6` | 64 | 91 | 30% |
| `08fdfed55` | 1,094 | 1,578 | 31% |
| `1945b9292` | 47 | 488 | 90% |
| `c2a2ad568` | 97 | 472 | 79% |
| `5543e8a4d` | 120 | 1,074 | 89% |
| `38dbdcc49` | 125 | 1,168 | 89% |
| `eb94f1447` | 2 | 6 | 67% |
| `46585f3fc` | 316 | 610 | 48% |
| `dc06e87b8` | 1,301 | 2,665 | 51% |
| `19cc9ed4f` | 376 | 2,006 | 81% |

Overall: 3,972 hunk-precision against 14,512 file-level impacted symbols, **73% smaller**. Hunk ≤ file held on 15/15 commits and all 15 reached hunk precision (the first run: 14/15 and 65%). The 15 commits are the newest 15 non-merge commits touching `crates/`, so the window moved when this branch gained commits; the change from 65% to 73% is not evidence that any code improved. One commit (`eddeae335`) shows no shrink (126 either way); why was not investigated.


### 12.10 P19.6 — Rebuild Compaction at Scale, Six Real Repositories (2026-12-20)

**Method.** The release `weave` (`--features team`, so `lang-extended` is on, as published) indexed each shallow clone (`--depth 1`, default-branch head on 2026-12-18/19) twice from a fresh `weave init`: once as shipped, once with `WEAVE_COMPACT_REBUILD=1`. Only that variable differs between the two runs of a row. Before each run the source tree was read once to warm the page cache. Wall-clock and peak RSS come from `/usr/bin/time`; database size from `stat`; page counts from `PRAGMA page_count`/`freelist_count` on the finished file; stage times from `WEAVE_INDEX_TIMINGS=1`. The VM is the shared 6-vCPU host described at the top of this document; the load average before a run was 1.3–5.0 (recorded for each run). One run per cell, no repeats.

`vscode`, `go`, `kubernetes` and `linux` ran on the `5f818f9` build. `rust` and `llvm` aborted on that build (§12.11), so their pair ran on a build carrying the §12.11 fix, later confirmed on the pushed commit (§12.11); compare a row only with itself.

| Repository (commit) | Files | Nodes / edges in the DB | Free pages | DB as shipped | DB compacted | Δ size | `compact_ms` | Index time as shipped |
| :--- | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| `microsoft/vscode` (`efda38e7`) | 18,659 | 803,880 / 2,439,639 | 3.10% | 776.1 MiB | 712.6 MiB | −8.19% | 12.7 s | 298.7 s |
| `golang/go` (`203c30e5`) | 12,722 | 160,747 / 1,397,200 | 7.64% | 258.6 MiB | 228.5 MiB | −11.64% | 4.0 s | 79.9 s |
| `rust-lang/rust` (`1e69bab43`) | 42,151 | 460,752 / 3,560,900 | 3.29% | 628.4 MiB | 574.7 MiB | −8.55% | 9.2 s | 271.2 s |
| `kubernetes/kubernetes` (`1218fe6f`) | 27,164 | 1,241,882 / 6,308,411 | 1.70% | 1,255.0 MiB | 1,170.2 MiB | −6.76% | 21.4 s | 575.1 s |
| `torvalds/linux` (`015013480`) | 74,235 | 2,122,050 / 4,446,230 | 12.49% | 1,819.6 MiB | 1,525.3 MiB | −16.17% | 32.6 s | 764.6 s |
| `llvm/llvm-project` (`c06992506`) | 86,243 | 1,201,388 / 6,733,935 | 4.13% | 1,559.6 MiB | 1,415.9 MiB | −9.21% | 28.5 s | 839.3 s |

Node and edge counts are identical between the two runs of every row, so compaction changed no content.

| Repository | Wall-clock as shipped → compacted | Peak RSS as shipped → compacted |
| :--- | ---: | ---: |
| `vscode` | 298.7 s → 297.7 s | 796.9 MiB → 775.2 MiB (−2.7%) |
| `go` | 79.9 s → 84.2 s | 296.1 MiB → 293.6 MiB (−0.9%) |
| `rust` | 271.2 s → 278.2 s | 565.4 MiB → 613.9 MiB (+8.6%) |
| `kubernetes` | 575.1 s → 560.0 s | 960.7 MiB → 1,030.1 MiB (+7.2%) |
| `linux` | 764.6 s → 654.1 s | 1,807.7 MiB → 1,826.3 MiB (+1.0%) |
| `llvm` | 839.3 s → 930.9 s | 1,155.5 MiB → 1,232.2 MiB (+6.6%) |

**What this shows.**

- The database shrinks 6.8–16.2%. `VACUUM` frees more than the free pages it starts with, because it also repacks partly filled ones: `linux` lost 75,326 pages from 58,190 free, `vscode` lost 16,264 from 6,166.
- The cost of the step itself is `compact_ms`: 4.0–32.6 s, 3.4–5.1% of that repository's index time. The wall-clock differences between the paired runs (−110.5 s to +91.6 s) are larger than that cost and point both ways, so they are VM noise, not compaction; do not read them as speed-ups or slowdowns.
- Peak RSS moved between −2.7% and +8.6% with no consistent direction, from single runs. It is not reduced by compaction, and it may rise by up to about 80 MiB on the larger repositories.
- The six numbers fit the `performancev1.md` §11 self-index result (−21% on a 41.77 MiB index) only in direction: the saving depends on how many pages were free, which ranged from 1.7% to 12.5% here.
- Not decided: whether `WEAVE_COMPACT_REBUILD` should be on by default. That is a product call on roughly 4% more index time for a 7–16% smaller file. One thing to fix first: `storage.compact()?` propagates, so a `VACUUM` failure (for example no temp space for its copy of a 1.8 GiB file) aborts the rebuild instead of publishing the uncompacted one.

**Stage timings of the shipped build** (`WEAVE_INDEX_TIMINGS=1`, uncompacted runs), because they show where the time goes at this scale:

| Repository | `nodes_ms` | `edges_ms` | `optional_ms` (docs, vector chunks, FTS text) | `total_ms` | `optional_ms` share |
| :--- | ---: | ---: | ---: | ---: | ---: |
| `vscode` | 84,350 | 28,431 | 173,430 | 297,206 | 58% |
| `go` | 29,453 | 18,575 | 27,191 | 79,398 | 34% |
| `rust` | 53,835 | 42,367 | 166,249 | 269,780 | 62% |
| `kubernetes` | 91,469 | 26,390 | 433,768 | 573,394 | 76% |
| `linux` | 237,535 | 75,707 | 392,467 | 758,319 | 52% |
| `llvm` | 213,604 | 213,531 | 383,925 | 835,046 | 46% |

The published `weave` spends 34–76% of a full index in the optional stage. These runs are of the shipped configuration with `lang-extended` on, which indexes data files as well as code: `kubernetes` produced 1.24 M nodes here against the 211,159 symbols of §3, and took 575 s against 76 s, because the two measure different builds (§3 is the 8-language `weave-core`). Do not compare them as before/after.

**Limitations.** Single runs on a shared host; six repositories, none re-run for variance; `go`, `vscode`, `kubernetes` and `linux` on one build, `rust` and `llvm` on another. No large-repository before/after exists for P19.5's FTS change (it would need a pre-change build), only these absolute stage times.

### 12.11 ROBUST-01 — `weave index` Aborted on Deeply Nested Source (2026-12-20)

Measuring §12.10 surfaced a crash. On the shipped build, `rust-lang/rust` and `llvm/llvm-project` both died with `thread '<unknown>' has overflowed its stack` / `fatal runtime error: stack overflow, aborting`, 29.5 s and about 80 s into the index. The `rust` trigger is `tests/ui/parser/survive-peano-lesson-queue.rs`, 8,121,886 bytes of generated code; its own header sets `RUST_MIN_STACK=33554432` because rustc needs a 32 MiB stack to compile it. The `llvm` trigger file was not identified.

A synthetic file shows the same limit across languages (`S(` repeated `d` times, `Z`, then `)` repeated `d` times, as one expression in a function; `weave index` exit status 134 is the abort):

| Language | Passes | Aborts |
| :--- | :--- | :--- |
| Rust | 500, 1,000 | 2,000, 3,000, 5,000, 10,000, 20,000, 40,000 |
| JavaScript, Python, Go, Java | 1,000 | 5,000 |

Every extractor recurses once per AST level, and parser-pool workers had Rust's default 2 MiB stack. Fix: the pool (`bounded_parser_pool`, falling back to default stacks if the host refuses the reservation) and the thread every command runs on now have a 256 MiB stack (`weave_graph_parse::EXTRACT_STACK_BYTES`); the stack is address space, committed only when a deep file uses it. `parser_pool_survives_a_deeply_nested_source_file` (20,000 levels) aborts the test process when the stack size is removed (checked) and passes with it. With the fix, on the working tree, `rust-lang/rust` indexed in 271 s (579 MB peak RSS) and `llvm-project` in 839 s (1.18 GB), the "as shipped" rows of §12.10. Checked on one repository that never overflowed: `golang/go` indexed with the fixed build in 70.9 s at 285.0 MiB peak RSS, against 79.9 s at 296.1 MiB with the `5f818f9` build, with identical node and edge counts (160,747 / 1,397,200). The load average was 0.9 against 1.6, so the time difference is not attributable; the RSS did not rise. One repository, one run.

**Redo on the pushed commit.** Commit `7c6a5dc` (branch `feature/tokenOpt`, the commit carrying this fix) was built fresh and run against the same two clones with no prior `.weave` state. `rust-lang/rust` indexed 42,151 files (459,722 symbols, 1,276,823 edges) in 337.4 s, peak RSS 592.3 MiB, exit 0. `llvm-project` indexed 86,243 files (1,200,071 symbols, 2,993,986 edges) in 899.0 s, peak RSS 1,214.6 MiB, exit 0. Neither overflowed. The wall-clock and RSS differences against the working-tree run above are within the VM-noise range already noted for §12.10 (shared, variable load); no node or edge count is comparable across the two rows, since §12.10 reads nodes/edges from the finished database and this run reports the CLI's own extraction-time symbol/edge counts.

### 12.12 `team`/`custom` Gain `viz`, `watch`, `framework-routes` as Defaults (2026-12-20)

After §2's revision `b971593`, `weave-graph-cli/Cargo.toml` changed `team = [..., "viz", "watch"]` and `custom = [..., "framework-routes"]` (`custom` already inherits `team`). Rebuilt fresh on the same VM, `--no-default-features`:

| Build | Cargo Features | Binary Size (Bytes) | Binary Size (MiB) | Delta vs §2's row |
| :--- | :--- | ---: | ---: | ---: |
| **Standard (`team`)** | `--no-default-features --features team` | `14,291,368` | `13.63 MiB` | `+182.88 KiB` |
| **Custom (`custom`)** | `--no-default-features --features custom` | `14,759,656` | `14.08 MiB` | `+188.16 KiB` |
| **Custom + Hygiene** | `--no-default-features --features "custom,hygiene"` | `14,789,672` | `14.10 MiB` | `+189.28 KiB` |

`cargo fmt --check`, `cargo clippy --workspace --all-targets --features custom -- -D warnings`, `cargo test --workspace --features custom`, `scripts/verify_envelope.sh` (6/6) and `scripts/feature_isolation.sh viz watch framework-routes` (PASS, `rss_kb` within 128 KB of `default`, `query_us` within +25%) all pass on this build. Published-archive sizes (Cargo defaults on, extended languages) are `46,662,728` B (`weave`, 44.50 MiB) and `47,130,728` B (`weave-custom`, 44.95 MiB), against §11.2's `v1.0.1` figures of `46,674,280` B / `47,135,176` B — both slightly smaller, not larger; `viz` adds no code of its own, `watch`/`framework-routes` are small next to `lang-extended`'s 21 grammars, and other code changed between the two builds (ROBUST-01's stack handling, GRAPH-04's new symbol kind), so the net direction here is not attributable to this feature change alone.

### 12.13 `weave pr-review`'s Report Redesigned for a Human Reader (2026-12-20)

Reviewing the `Blast-Radius Review` CI job's own posted comment (commit `575ddf0`'s diff against `origin/develop`: 1,842 impacted symbols, 49 exported symbols, 27 modules, 79 changed files) found it 28,119 bytes and 1,300 findings, every one `warning` severity. Of the 1,299 `phantom:` (unresolved-reference) findings: 1,243 were in `.rs` files — a Rust build already rejects an undefined name, so these are calls the resolver failed to follow (stdlib/local methods, external types, this repo's own `enum`/`trait`/`type`-alias names not yet indexed — GRAPH-05), not missing symbols — the remaining 56 were `.py`/`.sh`. Three further defects, found reading the same comment: `module_label` (`weave-graph-core/src/modules.rs`) broke a tie between equally-sized directories with `HashMap::into_iter().max_by_key()`, so the same diff could label a module differently on different runs; the "Exported contract surface touched" section listed `Cargo.toml` dependency keys and shell-script function names next to real library API; "Candidate tests" listed fixture helpers (`Repo::new`, `Fixture::write`) alongside real tests.

**Fixed** (`blast.rs`, `blast/render.rs`, `pr_review.rs`, `pr_review/render.rs`, `modules.rs`):

1. A Rust/Go/Java/C/C++ unresolved reference is now `info` severity, not `warning` — `verify::compiler_checked` names the five languages whose build already rejects an undefined name.
2. Phantom findings group per file (`Finding.items: Vec<String>`, one finding per file naming every unresolved reference in it) instead of one finding per name.
3. Findings sort by severity, then by rule (`guardrail_modified` > `contract:` > `policy:` > `hygiene-` > `oversized-blast-radius` > `phantom:`), then by id — real warnings and blockers always lead the list.
4. `module_label` sorts candidates by count desc then name asc and takes the first, a deterministic tie-break (regression test `module_label_breaks_a_tie_by_directory_name_every_time`, 32 iterations); module rows in the report are sorted by impacted-symbol count, duplicate labels get a numbered suffix, and each row names its top-3 most-affected files.
5. The exported-touched section splits into "Exported API touched" (real source) and "Scripts and config keys" (`is_support_path`: build/config/data file extensions and `scripts/`/`examples`/`benches` paths).
6. `is_runnable_test` only counts a free function named `test_*` or in a test path, and a method only when it is both in a test path and named like a test — excludes fixture helpers.
7. The report leads with one H2, a one-line facts summary, and a `Next steps` list (blockers to resolve, warnings to review, linked repos to re-check, tests to run, largest impacted modules); long sections (changed files, impacted symbols/modules, exported API, scripts/config, tests) collapse behind `<details>` on markdown (`--format html`'s `<pre>` keeps flat lists, via a `collapse: bool` threaded through every renderer).

**Verification**, re-running `weave-custom pr-review --format json`/`--format md` against the identical diff (fresh clone at the branch tip, same base):

| Metric | Before | After | Delta |
| :--- | ---: | ---: | ---: |
| Findings | 1,300 | 61 | `-95.3%` |
| — `warning` severity | 1,300 | 6 | `-99.5%` |
| — `info` severity | 0 | 55 | n/a |
| Markdown comment size | 28,119 B | 17,579 B | `-37.5%` |
| JSON report size | ~1,000,000 B | 539,282 B | `-46.1%` |

Module labels were spot-checked across 3 repeated runs of the same diff: identical label assignment and ordering every time (previously non-deterministic on a tie). `cargo fmt --all --check`, `cargo clippy --workspace --all-targets --features custom,hygiene -- -D warnings`, `cargo clippy --workspace --all-targets -- -D warnings` (default features), `cargo build --workspace --no-default-features`, and `cargo test --workspace --features custom,hygiene` (514/514 in `weave-graph-cli`, 0 failed) and `cargo test --workspace -p weave-graph-cli` (default features, 232/232) all pass. `cargo llvm-cov --package weave-graph-cli --features custom,hygiene --summary-only`: 92.38% line coverage crate-wide (above the 90% floor; the newest files, `blast/render.rs` 91.13% and `pr_review/render.rs` 83.61%, are both under the crate average but the crate total clears the gate).

**Not done at the time**: GRAPH-05 itself (the 97 of the 1,243 Rust phantom names that are this repo's own unindexed `enum`/`trait`/`type`-alias/`union` names) stayed open — this change only stopped misclassifying the resulting noise as a `warning`, it did not index those item kinds. Closed next, §12.14.

### 12.14 GRAPH-05 — Rust `enum`/`trait`/`type`/`union`/`macro_rules!` Indexed (2026-12-20)

`extract/rust.rs` indexed only `struct`, `function` (free and `impl`-scoped), `const` and `static` items — the same shape of gap GRAPH-04 closed for `const`. Fixed: new `walk()` match arms record `enum_item`/`union_item` as `SymbolKind::Enum`/`Union`, `type_item` as `SymbolKind::TypeAlias`, `macro_definition` as `SymbolKind::Macro`, and `trait_item` as `SymbolKind::Trait` — the last also pushes its own scope before recursing into its body, so a trait's default-method symbols qualify under the trait name the same way an `impl` block's methods already do. No other `SymbolKind`-matching code in the workspace (`contract::visibility_rule`, `blast::is_runnable_test`, `rbac`) exhaustively matches the enum, so the five new variants needed no changes outside the extractor and `model.rs`'s own `as_str()`.

**Real-repository before/after** (this repo's own source, fresh `git clone` at the pre-fix tip `e39b8a3` vs. the same tree with the fix, both `weave init --mode single && weave index`):

| Metric | Before | After | Delta |
| :--- | ---: | ---: | ---: |
| Symbols (extraction stage) | 4,325 | 4,411 | `+86` |
| Edges (extraction stage) | 23,709 | 23,851 | `+142` |
| Total symbols (incl. docs/markdown) | 4,344 | 4,430 | `+86` |
| Total edges | 25,165 | 25,345 | `+180` |

The 86 new symbols: 45 `enum`, 27 `type_alias`, 12 `trait`, 1 `union`, 1 `macro`. The edge increase is larger than the new-symbol count because an `impl Trait for Type` block's `IMPLEMENTS` edge previously had no trait symbol to resolve against — indexing the trait gives the resolver a real target, confirmed live: `resolve::tests::implements_edge_resolves_to_the_trait_symbol` (`weave-graph-parse/src/resolve/tests.rs`) used to document the miss (`trait Greet {}` indexed nothing, so the `IMPLEMENTS` edge could never resolve) and now asserts the opposite — the edge resolves to `a.rs#Greet`.

**Exit criterion met** (the doc's own stated closure: re-run P18.15 and the §11–§12 footprint measurements):

- P18.15 (`weave-graph-core`, five real mutations): recall held at 9/9 (1.00) — none of the five mutated functions are inside the new item kinds, so this confirms no regression, not a new win.
- 500k-symbol synthetic memory gate (`scripts/pipeline_rss.sh`): 60 MiB indexing / 24 MiB MCP session, both inside the 80 MiB budget — unaffected, as expected: the synthetic corpus is `pub fn symbol_N() {}` only, with no enum/trait/union/type/macro items to exercise the new code.
- `cargo fmt --all --check`, `cargo clippy --workspace --all-targets -- -D warnings` (default features) and `--features custom,hygiene -- -D warnings`, `cargo build --workspace --no-default-features`, `cargo test --workspace` (232/232 default) and `--features custom,hygiene` (514/514) all pass. `cargo llvm-cov --package weave-graph-parse --all-features --summary-only` (after `cargo llvm-cov clean --workspace` — mixing a plain `cargo build`/`test` with an instrumented `llvm-cov` build in the same target directory silently stales the profile data and under-reports every file, the cause of an initial 55% reading for `extract/rust.rs` that a clean rebuild corrected): 90.41% total lines, above the 90% floor.

**Limitation**: trait method *declarations* without a body (`fn bye(&self) -> String;`, parsed as `function_signature_item`, a distinct tree-sitter node from `function_item`) are still not indexed as symbols — a narrower, separately named gap this fix did not take on.

### 12.15 RELEASE-02 — Shipped-Archive Size Gate (2026-12-20)

`release.yml`'s `build-binaries` job (the matrix that builds every published `weave`/`weave-custom` archive, across every target) had no size check at all: `scripts/profile_matrix.sh` only measures `--no-default-features` plus one feature at a time (`core`, `fts`, `lang-extended`, `vector`, `slm`), never the actual `team`/`custom` feature sets with Cargo defaults on that the release matrix builds — the artifact-budget CI job gates only the `core` profile.

Fixed: a step added right after each matrix entry's build step (both the native and `cross`-built paths) reads the just-built binary's byte size and fails that job if it exceeds 52,428,800 bytes (50 MiB) — gating the literal binary the next step packages and publishes, not a proxy build.

Measured while adding it (`x86_64-unknown-linux-gnu`, this branch, matching `release.yml`'s own `--features team`/`--features custom`):

| Variant | Bytes | MiB | Budget |
| :--- | ---: | ---: | ---: |
| `team` | 46,703,080 | 44.55 | 50 |
| `custom` | 47,182,280 | 45.00 | 50 |

Both pass with headroom (published `v1.0.1` was 44.51 / 44.95 MiB; `team`/`custom` gaining `viz`/`watch`/`framework-routes` as defaults since then moved these by well under 1%).

**Found while measuring, fixed alongside**: building `--features team` alone (without `hygiene`, without `pr-review`) emitted a real `dead_code` warning — `verify::compiler_checked` is called only from `pr_review.rs`, which is itself `#[cfg(feature = "pr-review")]`-gated, a feature `custom` enables and `team` does not. `cargo clippy --workspace --all-targets -- -D warnings` never caught this because `--all-targets` also builds the crate's test binaries, where a `#[cfg(test)]` call masked it; the plain release `cargo build --bin weave --features team` that `release.yml` actually runs has no such mask. Fixed the same way P19.19 already gated other pr-review-only helpers: `#[cfg(feature = "pr-review")]` on `compiler_checked`'s definition. Re-verified: `cargo build --release --locked --bin weave --features team` is warning-free; `cargo test --workspace` (232/232) and `--features custom,hygiene` (514/514) still pass; `cargo clippy --workspace --all-targets -- -D warnings` and `--features custom,hygiene -- -D warnings` both clean.

### 12.16 REPORT-02 — `weave pr-review` Flags Untested Exported Changes (2026-12-20)

`weave pr-review` had `exported_touched` (directly-edited exported symbols) but nothing said whether any of them actually had test coverage, in the graph's own terms rather than a file naming convention.

Fixed: `BlastReport` gained `untested_touched` — `exported_touched` filtered to symbols with no `CALLS_EXACT`/`CALLS_DYNAMIC` edge whose source node passes `blast::is_runnable_test` (a free `test_*` function, or a `test`-named method in a test path — the same real-caller check `collect_candidate_tests` already uses, not a path/name guess on the *changed* symbol itself). `pr_review.rs`'s `untested_change_findings` turns this into one `warning` finding per file, grouped the same way `verify_findings` groups phantom references.

**Verification against P18.15's five real mutations** (`weave-graph-core`, isolated single-crate index, matching that evaluation's own method): four of the five mutated lines sit inside already-private helpers (`bfs_within_many`, `comment_lines_above`, a module-private `const`) — correctly outside this exported-only check's scope, the same boundary `exported_touched` already draws. The fifth, `changes.rs`'s `pub fn is_test_path` — confirmed by P18.15 to have a real test caller (`test_paths_cover_rust_jvm_jest_and_rspec_layouts`) — is correctly absent from `untested_touched` after indexing a real PR branch that touches it: `exported_touched: ["is_test_path"]`, `untested_touched: []`. Precision: no false positive on a real, well-covered exported function.

Recall confirmed with a dedicated fixture rather than a sixth real mutation (none of the five touch an actually-untested exported symbol): `untested_touched_flags_an_exported_symbol_with_no_test_caller` (`blast/tests.rs`) indexes a real two-function PR, `do_thing` (called by `test_do_thing`, a real graph edge, not a naming-convention match alone) and `untested_thing` (no caller at all) — only `untested_thing` is flagged.

`cargo test --workspace` (233/233 default) and `--features custom,hygiene` (517/517) pass; `cargo fmt --all --check`, `cargo clippy --workspace --all-targets -- -D warnings` (default and `--features custom,hygiene`) are clean.

### 12.17 P19.14 — Real-Repository Memory vs. Core Invariant 4, Profiled (2026-12-20)

Core Invariant 4 states peak memory must never exceed 80 MiB for 500k symbols. The `kubernetes` figures already in this document (§1, `209.4 MiB` peak / `111.6 MiB` MCP RSS) were measured against `weave-core` (8-language, `--no-default-features`), not the configuration that actually ships: `weave`/`weave-custom` both carry `lang-extended` (plus `fts`+`vector`) as Cargo defaults. Re-indexed `kubernetes/kubernetes` from scratch with the real shipped-default binary (`--features custom`, which pulls in `lang-extended` by default) to find the real-world peak.

**Method**: `WEAVE_INDEX_TIMINGS=1 weave index`, with a background sampler polling `/proc/<pid>/status` `VmRSS` every 0.2 s against elapsed time, correlated against the run's own per-phase timing breakdown.

**Result** (full re-index, `files=27145 symbols=1,252,050 edges=1,698,844`, `639.48 s` total — `8.4×` more symbols than the `weave-core` run's `211,159`):

| Phase | Window | Peak RSS | Avg RSS |
| :--- | :--- | ---: | ---: |
| `nodes` (parse) | 0.0–127.9 s | 323.1 MiB | 227.5 MiB |
| `project_index` | 127.9–132.9 s | 299.7 MiB | 281.6 MiB |
| `edges` (resolve) | 132.9–161.5 s | 312.2 MiB | 229.6 MiB |
| `recreate_indexes` | 161.5–171.9 s | 220.7 MiB | 220.6 MiB |
| `optional` (FTS5 + vector) | 171.9–625.9 s | **1,022.1 MiB** | 742.9 MiB |
| `promote` | 625.9–639.5 s | 585.3 MiB | 585.3 MiB |

Overall peak: **1,022.1 MiB** at `t=198.0s`, inside `optional`. MCP session against the finished index (20 `weave_repo_map` calls over stdio): `1:24.38` wall, **508.3 MiB** (`520,528` KiB) peak RSS.

**Finding**: the core graph-building pipeline — the part Core Invariant 4's envelope actually describes (parse, project-index, edge-resolve, index-recreate) — peaks at only `323.1 MiB` for 1.25M symbols, a reasonable scaling from the invariant's `80 MiB`/`500k` reference point. The `optional` stage — FTS5 full-text indexing plus vector embeddings, both Cargo defaults in every shipped tier (`fts`+`vector` ship in `team` and `custom` alike) — is responsible for **71.0%** of total indexing wall time and more than **3×** the peak RSS of the core pipeline (`1,022.1 MiB` vs `323.1 MiB`). This is the real, measured root cause behind the invariant's real-world violation on a repository this size: not the core graph builder, but the optional indexing stage that ships on by default.

This is a profiling result, not a fix: no code changed. The exit criterion this doc's own P19.14 entry sets — "profile, then either add a real-corpus gate or restate the invariant's scope" — is a product decision not yet made; see `docs/impl.md` and `docs/issues.md` (PERF-G20) for status.

### 12.18 P19.15 — `callers`/`callees` Latency Asymmetry, Profiled (2026-12-20)

An earlier measurement found `weave query callers(...)` and `callees(...)`/`impact(...)` latency diverging sharply on large repositories, read as a direction-based slowness. Root-caused on the VM against cached `torvalds/linux` (`1.3 GiB` `.weave/graph.db`, `4.4M` edges) and `kubernetes` (`418 MiB`, matching `extractor_version`) indexes: the two query paths have completely independent cost models, and the earlier numbers are an artifact of which symbol was benchmarked, not a stable per-direction cost.

**`callees`/`impact`** (`query.rs`'s `run_unmasked`/`run_masked`): call `CsrGraph::load(storage)` on every invocation, rebuilding the full adjacency structure from every edge in the database — a cost that scales with total repo edge count, not with the query's own traversal size. Confirmed: `callees(printk)` (near-zero actual callees) took `21.11 s` cold / `~11.1–11.5 s` warm across repeated runs; `callees(rspi_can_dma)` (an obscure leaf, 2 results) took `11.52 s` — nearly identical to warm `printk`, confirming a fixed per-call cost independent of result size.

**`callers`** (`query.rs`'s `callers_text`): does not use the CSR. A hand-rolled, **unbounded-depth** BFS via `storage.get_callers` (one indexed SQL query per queued node, backed by `idx_edges_target`, each individually O(k)), computing the symbol's entire transitive upward closure with no depth limit. Confirmed: `callers(rspi_can_dma)` (near-zero callers) = `0.01 s`. `callers(printk)` (a kernel-wide hub) = `38.31 s`, `488,831` output lines — the symbol's near-total upward closure. `callers(mutex_lock)` (`162,770` direct callers) **did not finish in 120 s**. Cross-validated on `kubernetes`: `callers(errnoErr)` (`45,195` direct callers) = `9.22 s`, `97,960` lines; `callees(errnoErr)` = `3.50 s`, no results — matching the original measurement's kubernetes and linux rows almost exactly, for the reasons above rather than a direction-based bug.

**Finding**: two orthogonal cost drivers, not one. `callees`/`impact` pay a repo-size-scaled fixed `CsrGraph::load` cost on every call. `callers` pays a symbol-popularity-scaled unbounded BFS cost, one SQL round-trip per node, no depth cap — which can blow up catastrophically for a hub symbol (confirmed: did not finish in 120 s for `mutex_lock`). Neither is "faster" or "slower" in general; each degrades on a different axis (total repo size vs. the specific symbol's caller-closure size).

Profiling result only, per this doc's own P19.15 exit criterion ("profiling result recorded before any fix") — no change to `callers_text` or the `CsrGraph::load` call sites. See `docs/issues.md` (PERF-G21).

### 12.19 GRAPH-06 — File-Level `IMPORTS` Edges Now Resolve (2026-12-20)

Every extractor that records a file-level `IMPORTS` structural edge (a top-level `use`/`import`, not an in-function dynamic import) uses the placeholder moniker `format!("{path}#<module>")` — matching `moniker::build(path, "<module>")` — as that edge's source, in `rust.rs`, `python.rs`, `go.rs`, `ecma.rs`'s static-import case, and a dozen other language extractors. `ProjectIndex::add_file` only interned real symbol monikers from `file.symbols`, never this placeholder, so `resolve_ids`'s moniker lookup for the edge's source returned `None` and the edge was silently dropped before ever reaching storage. Measured on this repo's own index before the fix: 7 stored `IMPORTS` edges total, all 7 incidental (SQL/YAML extractors pointing at a real symbol instead of the placeholder) — zero from any real Rust `use`, Python/Go import, or JS/TS static import.

Fixed: both node-producing passes (`full_reindex`'s inline closure and `upsert_all_nodes`, used by `incremental_reindex`) now write one extra `module_node` per successfully parsed file — `symbol: "<module>"`, `kind: "module"`, `line_start`/`line_end: 0`, `signature: ""` — giving every file's placeholder moniker a real `NodeId` to resolve `IMPORTS` (and the handful of structural `calls` that use the same placeholder as a caller, e.g. `css.rs`'s `var()` tracking) against.

`line_start`/`line_end: 0` double as a built-in filter: `innermost_overlapping`'s `n.line_start <= hi && n.line_end >= lo` never matches a real 1-indexed hunk range, so this node is invisible to `weave blast`/`pr-review`'s hunk-based "touched" detection without any extra check, and `source_span`'s `start < end` guard returns `None` for it, so FTS/vector indexing fall back to its bare `"<module>"` symbol text rather than reading out-of-range source — a small, deliberate amount of noise (one low-relevance `"<module>"` token per file) in full-text search, not a panic risk.

Re-indexed this repo's own tree after the fix: 4,770 symbols (+359 over the pre-fix 4,411, one `module_node` per parsed file), 25,293 edges, **1,400 `IMPORTS` edges** (7 → 1,400), now including real entries such as `test_builder.rs` → `crates/weave-graph-core/src/storage.rs#Storage` and `crates/weave-graph-python/src/backend.rs` → `crates/weave-graph-core/src/model.rs#Edge`.

This changes exact node/symbol counts repo-wide (every file gains one node), so five existing tests with hardcoded counts were updated to match: `index::tests::full_reindex_indexes_symbols_and_cross_file_edges`, `index::tests::failed_incremental_promotion_preserves_the_active_graph`, `index::tests::unparseable_unsupported_and_unreadable_files_are_skipped_not_fatal`, `federation::tests::linking_two_repos_with_a_name_collision_keeps_both_isolated`, `watch::tests::blast_radius_counts_the_transitive_closure_from_changed_files`, and three `cli_e2e.rs` cases (`test_cli_incremental_index_and_fast_path_over_git`, the two `watch`-feature tests, and the RBAC consistency test — the last confirms the module node is itself RBAC-masked for a non-internal identity, since its empty signature never passes `contract::visibility_rule`, so a masked view's symbol count is unaffected).

`cargo test --workspace` (233/233) and `--features custom,hygiene` (517/517) pass; `cargo fmt --all --check`, `cargo clippy --workspace --all-targets -- -D warnings` (default and `--features custom,hygiene`) are clean; `cargo build --workspace --no-default-features` succeeds.

**Found immediately after, fixed alongside**: the module node's empty signature and literal `"<module>"` name ride several languages' visibility rules straight to "public" on empty input — Python's "doesn't start with `_`" and C/C++'s "doesn't start with `static`" both default true. Under RBAC (`rbac::is_public`) this would leak a file's path to a masked viewer even when every real symbol in it is private, and under `weave query`'s `--visibility public` filter it would spuriously match. Fixed: both call sites now treat `kind == "module"` as never public, with a regression test on each (`rbac::tests::is_public_never_treats_the_module_anchor_node_as_public`, `query::tests::visibility_filter_never_matches_the_module_anchor_node`). `cargo test --workspace --features custom,hygiene` 519/519.

### 12.20 P19.11 — Agent Skill Files (2026-12-20)

Added a tracked `skills/` directory with one file per task: `explore.md` (locate symbols/call sites before touching code — `weave search`/`weave query`/`weave export`), `change.md` (impact before an edit via `weave blast`, then the real working-tree impact and `candidate_tests` after committing), `review.md` (a risk-scored artifact via `weave pr-review`/`weave policy lint`, Custom tier only — points a Standard-tier user at `weave blast` instead), and `verify.md` (the final pre-flight gate, plus `weave hooks install` to automate it as a `pre-push` hook). Each file says when to use it, which sibling to use instead, and which edition it needs — `weave verify`/`weave blast`/`weave query`/`weave search`/`weave check-contracts` all ship in Standard (`weave`); `weave pr-review`/`weave policy` need Custom (`weave-custom`). Every step branches on `weave verify`'s `pass`/`fail`/`incomplete` (0/1/2) exit codes rather than treating `incomplete` as a pass.

Exit criterion: `skill_files_never_name_an_unknown_weave_subcommand` (`weave-graph-cli`'s `tests.rs`) calls `Cli::command()` (the same `clap::Command` tree the real binary parses against) and scans every `skills/*.md` file for a `weave <subcommand>` or `weave <subcommand> <nested>` mention, failing if it isn't a real node in that tree — not a hardcoded duplicate list, the actual compiled command set (Core Invariant 9). Gated under `--features federation,fts,pr-review,policy-lint` (satisfied by `--features custom,hygiene`, the build with every mentioned subcommand compiled in) since `weave pr-review`/`weave policy` don't exist in a plain `cargo test` build. Caught two real authoring bugs while writing it: a markdown line pairing `` `weave` and `weave-custom` `` (a bare product-name mention, not an invocation) initially mis-parsed as `weave and`, and two code spans joined without a space (`` `weave blast`/`weave check-contracts ... ` ``) mis-parsed as one subcommand name — both fixed (the first in the test's own self-closed-code-span check, the second by adding a space in `verify.md`'s prose).

`cargo test --workspace --features custom,hygiene` 520/520; default `cargo test --workspace` 234/234 (the new test is feature-gated off, as expected, since `pr-review`/`policy-lint` aren't compiled into that build); `cargo clippy --workspace --all-targets -- -D warnings` and `--features custom,hygiene -- -D warnings` both clean.

### 12.21 P19.12 — Callable-API Listing Before a Write (2026-12-21)

New MCP tool `weave_imports`: given a file path, it finds that file's `<module>` anchor node (GRAPH-06, §12.19), follows every `IMPORTS` edge out of it, and returns the signature of each resolved target grouped by file — the same `WiringCard`/`render_cards` shape `weave_file_api` already uses, so a client renders it the same way. It applies no `contract::visibility_rule` exported-only filtering (that lives in `weave-graph-parse`, which `weave-graph-mcp` deliberately does not depend on by default): a resolved `IMPORTS` edge already means "the thing actually being imported," so every target it points at is returned as-is. An RBAC mask, when present, is applied per target exactly as `weave_file_api` applies it, so a masked viewer sees the same redacted placeholder rather than the real signature.

Registered as a ninth base MCP tool (`handle_tools_list`, `handle_tools_call`), and added one sentence to the server's static `initialize` `instructions` string pointing an agent at it before writing a cross-file call.

Token cost, measured with the P18.0 harness (`token_harness.rs`) against this repo's own crates (`weave-graph crates/` corpus, 40 sampled files): reading the full source of every file a given file resolves an `IMPORTS` edge to — what an agent does today to see what's callable — costs a median 5,096 cl100k tokens (one call per file, more for files with several imports); `weave_imports` returns the same information, just the signatures, in one call for a median 128 cl100k tokens — a ~40x reduction. (The harness's small synthetic fixture corpus has no real cross-file imports between its sample files, so this row reads 0/0 there; the measurement above is the ignored `workspace_corpus_token_report` run against real source, `cargo test -p weave-graph-cli --test token_harness -- --ignored --nocapture workspace_corpus_token_report`.)

`cargo test --workspace` 234/234 and `--features custom,hygiene` 524/524 (four new `weave-graph-mcp::imports::tests` plus the updated `handle_tools_list` tool count); `cargo clippy --workspace --all-targets -- -D warnings` clean for both feature sets; `cargo build --workspace --no-default-features` succeeds. The `instructions` fixed cost stayed within `token_harness.rs`'s 200-token tripwire (157 cl100k after the added sentence).

**Found immediately after, fixed alongside**: a background security review flagged that `weave_imports` masked each import target but never checked whether the queried file's own `<module>` anchor was visible first — a scoped or non-internal identity outside that file's `path_scope` could still list its resolved imports (and see any target that happened to be public), leaking the file's own existence and import structure. Fixed with the same `file_visible`-style guard `weave_file_api` already uses: if the mask would hide the anchor, `weave_imports` returns no cards at all, before touching its edges. Regression test `a_hidden_anchor_file_returns_no_cards_even_for_a_visible_target`. `cargo test --workspace --features custom,hygiene` 525/525.

### 12.22 P19.9 — Per-Language Grammar Features (2026-12-21)

Decision (user-confirmed, not unilateral): split `lang-extended` into one Cargo feature per grammar, keep every existing default unchanged (`team`/`custom` still enable all 21; the published archives don't shrink), and let a from-source build trim the languages it doesn't need. No grammar left the default tier.

`weave-graph-parse/Cargo.toml` gained `lang-bash`, `lang-csharp`, `lang-css`, `lang-dart`, `lang-elixir`, `lang-haskell`, `lang-html`, `lang-json`, `lang-kotlin`, `lang-lua`, `lang-php`, `lang-powershell`, `lang-properties`, `lang-r`, `lang-ruby`, `lang-scala`, `lang-sql`, `lang-swift`, `lang-toml`, `lang-yaml`, `lang-zig`, each gating only its own `dep:tree-sitter-x`; `lang-extended` is now their union, so enabling it (as `default` still does) turns every one of them on too — no other `#[cfg(feature = "lang-extended")]` site needed to also name the new features to keep working exactly as before. `weave-graph-cli/Cargo.toml` mirrors the same 21 as passthroughs, and — the one place this needed care — its own `lang-extended` had to list all 21 of *its own* names too (not just forward to `weave-graph-parse/lang-extended`), since this crate's own source checks these same feature names directly.

Every `#[cfg(feature = "lang-extended")]` on a real grammar's enum variant, `from_path` arm, `grammar()` arm, extractor module, and `extract()` dispatch arm (`language.rs`, `extract/mod.rs`) moved to that grammar's own feature. 17 further `Language` variants have no grammar dependency of their own — they parse with another language's grammar as a heuristic stand-in (ObjC/Metal/Cuda reuse C++; Svelte/Vue/Astro/Liquid/Cfml reuse HTML; Pascal/Luau reuse Lua; Cobol reuses Bash; VisualBasic reuses C#; Erlang/Nix reuse Elixir; Terraform reuses Ruby; ArkTs reuses TypeScript, Solidity reuses JavaScript, both core and gradeless). Each of those 12 non-core-riding ones now shares its host grammar's feature (so `lang-lua` alone, say, also gets Pascal and Luau recognized); the 5 riding a core-only grammar (ArkTs, ObjC, Metal, Cuda, Solidity) stay on the `lang-extended` umbrella, since there is no real per-dependency feature for a core grammar to hang off. The two match sites that collect several otherwise-unhandled variants into one arm — `extract/mod.rs`'s `_ => query_vm::extract(...)` catchall and `contract.rs`'s `_ => |_, _| true` visibility wildcard — moved to an `any(...)` of every real feature whose variant can reach them (10 and 14 terms respectively), so each stays reachable both under the full `lang-extended` umbrella and under any single one of its member features alone. `util.rs`'s two shared signature helpers (`first_line_capped`, `signature_by_body_kind`) followed their actual callers' features, not `lang-extended` as before — `signature_by_body_kind` turned out to have two callers (Kotlin, PowerShell), not the one the old comment claimed.

Verified past the usual gate: besides `cargo build --workspace` (default), `--no-default-features` and `--features custom,hygiene` plus `cargo test --workspace` (234/234) and `--features custom,hygiene` (525/525, unchanged counts — purely additive, zero regression) and clippy clean on both, every one of the 21 new features was built standalone (`cargo build -p weave-graph-parse --no-default-features --features lang-x`) to confirm each actually compiles alone — this caught two real bugs before they shipped: `contract.rs`'s wildcard was missing `lang-elixir` (Erlang/Nix ride it but have no rule of their own, so `--features lang-elixir` alone hit a non-exhaustive match), and `weave-graph-cli`'s own `lang-extended` didn't aggregate its own new per-language features at all, so `verify.rs`'s `language_name` wildcard (which checks this crate's own feature names) failed to compile even under the full default build — caught by the ordinary `cargo build --workspace` regression check, not a partial-feature spot check.

Measured end-to-end benefit: a release build (`cargo build --release -p weave-graph-cli`) with every language enabled (today's default) is 45,978,032 bytes (43.85 MiB); the same build with the six heaviest languages (`lang-csharp`, `lang-scala`, `lang-haskell`, `lang-swift`, `lang-kotlin`, `lang-sql`) left out — `--no-default-features --features lang-bash,lang-css,lang-dart,lang-elixir,lang-html,lang-json,lang-lua,lang-php,lang-powershell,lang-properties,lang-r,lang-ruby,lang-toml,lang-yaml,lang-zig` — is 23,367,344 bytes (22.29 MiB): 21.56 MiB smaller, matching the §11 estimate (21.46 MiB) closely. The trimmed binary was smoke-tested indexing a real `.py` and `.yaml` file side by side (`weave index` → 2 files, 5 symbols, 0 edges), confirming the remaining languages still parse correctly together.

## 13. `v1.0.2` Release Re-Measurement (2026-12-21)

P19.10 (signed build provenance + Sigstore signing) and the `release/<tag>` branch-creation fix are CI/release-pipeline-only changes — no indexing, query, or MCP code changed between `v1.0.1` and `v1.0.2`. Re-measured on the same remote VM (`6 vCPUs`, `11 GiB` RAM) used for every prior number in this document, after rebuilding against the real `v1.0.2` tag.

### 13.1 Binary Sizes (Linux `x86_64`, stripped release build)

| Build | `v1.0.1` | `v1.0.2` | Delta |
| :--- | ---: | ---: | ---: |
| `weave-core` (`--no-default-features`) | `13,386,032` B (`12.77 MiB`) | `13,611,056` B (`12.98 MiB`) | `+0.21 MiB` |
| `weave` (`--no-default-features --features team`) | `14,291,368` B (`13.63 MiB`) | `14,346,344` B (`13.68 MiB`) | `+0.05 MiB` |
| `weave-custom` (`--no-default-features --features custom`) | `14,759,656` B (`14.08 MiB`) | `14,831,464` B (`14.14 MiB`) | `+0.06 MiB` |
| `weave` (published, Cargo defaults on) | `46,674,280` B (`44.51 MiB`) | `46,717,768` B (`44.55 MiB`) | `+0.04 MiB` |
| `weave-custom` (published, Cargo defaults on) | `47,135,176` B (`44.95 MiB`) | `47,202,504` B (`45.02 MiB`) | `+0.07 MiB` |

Every delta is positive, small (`+0.09%` to `+1.68%`), and well inside the `< 15 MiB` core / `< 50 MiB` extended CI-gated budgets (P19.8). The growth is consistent with modest new code added since the `v1.0.1` tag (the `weave_imports` MCP tool, P19.9's per-language feature split) rather than anything introduced by P19.10 itself, which touched only `.github/workflows/release.yml`.

### 13.2 500k-Symbol Pipeline & MCP Session (`scripts/pipeline_rss.sh`, `weave-core` build)

| Measurement | `v1.0.1` | `v1.0.2` (two runs) |
| :--- | ---: | ---: |
| Pipeline peak RSS (`500,000` symbols, `14.21 s`) | `57.0 MiB` | `60 MiB`, `60 MiB` |
| MCP session peak RSS (`200` queries) | `13.0 MiB` | `24 MiB`, `24 MiB` |
| MCP session avg query latency | `3 ms` | `~24 ms`, `~25 ms` |

The MCP session numbers moved because `scripts/pipeline_rss.sh` calls `weave_impact_radius` with no explicit `direction` argument, so it exercises the tool's *current* default — changed from `callees` to `callers` in Phase 18 (P18.11) to match `weave blast`'s semantics. `callers` is an unbounded-depth, one-SQL-round-trip-per-node BFS (already documented as PERF-G21), while `callees`/`impact` is a fixed-cost CSR rebuild per call. This was confirmed, not assumed: re-running the identical 200-query session against the same freshly built 500k-symbol database with an explicit `"direction"` argument gives:

| `direction` | Total wall time (200 queries) | Avg query latency |
| :--- | ---: | ---: |
| `callers` (current default) | `5,103 ms` | `~25 ms` |
| `callees` (`v1.0.1`'s former default) | `681 ms` | `~3 ms` |

`callees` reproduces the `v1.0.1`-documented `3 ms`/query figure exactly. The `v1.0.2` pipeline/MCP RSS and latency increase is therefore fully explained by the already-shipped, deliberate P18.11 default-direction change and the already-documented PERF-G21 cost difference — not a new regression in either code path.
