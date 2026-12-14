# Weave Graph Performance & Profiling Analysis (v1)

> **Test Environment**: Remote Linux x86_64 VM (`vmi3759337`), 6 vCPUs, 11 GiB RAM (`11,960 MiB`), 8 GiB swap, Rust `1.100.0`, `perf` `6.8.12`.  
> **Revision**: Measured on `b971593` (after closing the 5-item §7 optimization roadmap: single-pass `edges.spill`, capped `AMBIGUOUS_HEURISTIC` fan-out, lazy CSR loading in `serve --mcp`, `vector.allow_mock` gate on `vec_chunks`, and contentless-delete FTS5 `content=''`, `contentless_delete=1`), compared directly against the pre-optimization baseline.

---

## 1. Executive Summary (Post-Optimization `b971593`)

1. **Compact Binary Footprint**: All release tiers remain well under the `< 15 MiB` envelope on Linux x86_64 — `weave-core` is **`12.84 MiB`**, `weave-team` is **`13.45 MiB`**, `weave-custom` is **`13.89 MiB`**, and `custom,hygiene` is **`13.92 MiB`** (`+28.19 KiB` delta).
2. **`kubernetes/kubernetes` (`383 MiB` / `32,124` files) — 21× Faster & 33× Smaller DB**:
   - **Standalone (`weave-core`)**: Indexing dropped from `~27m` / `~2.77 GiB` RSS / `9.86 GiB` DB (`91.8M` edges) to **`1m16.40s` (`76.39 s`)**, **`209.4 MiB`** peak RSS, and **`303.5 MiB`** `.weave/graph.db` (`1,750,686` edges).
   - **Custom (`weave-custom`)**: Indexed `18,926` files (`211,159` symbols) in **`2m00.56s` (`120.51 s`)**, **`267.0 MiB`** peak RSS, and **`399.2 MiB`** `.weave/graph.db`.
   - **MCP**: Went from `> 25 s` timeout to **`3.96 s`** (`core`, `111.6 MiB` RSS) and **`3.77 s`** (`custom`, `112.8 MiB` RSS).
3. **`torvalds/linux` (`1.9 GiB` / `97,313` files) — Sub-1 GiB Core DB & 2.27× Smaller Custom DB**:
   - **Standalone (`weave-core`)**: Indexed `65,922` files (`1,363,307` symbols, `4,420,838` edges) in **`5m01.33s` (`301.27 s`)** (`-40.8%`), **`307.8 MiB`** peak RSS (`-42.4%`), and **`972.7 MiB`** (`< 1 GiB`) `.weave/graph.db`.
   - **Custom (`weave-custom`)**: Indexed `65,931` files (`1,363,307` symbols, `4,422,142` edges) in **`8m46.20s` (`526.03 s`)** (`-24.2%`), **`1,261.4 MiB`** peak RSS, and **`1.31 GiB`** `.weave/graph.db` (**`2.27×` smaller** than `2.98 GiB`, eliminating `890 MiB` `symbol_fts_content` and `586 MiB` `vec_chunks`).
4. **Sub-10 ms Local Accuracy & MCP Speed**: On a multi-language (Rust, TypeScript, Python) ground-truth corpus, `weave query callers(...)` achieved **100.0% recall (8/8 TP, 0 FN)** in **`7.46–9.06 ms`** per CLI call, and batched MCP calls averaged **`1.64–2.83 ms/call`**.

---

## 2. Package / Binary Sizes (Linux x86_64)

Built with `cargo build --release -p weave-graph-cli --no-default-features ...` (`opt-level = 3`, `lto = "fat"`, `codegen-units = 1`, `panic = "abort"`, `strip = true`):

| Tier | Cargo Features | Binary Size (Bytes) | Binary Size (MiB) | Delta vs `core` |
| :--- | :--- | ---: | ---: | ---: |
| **Standalone (`core`)** | `--no-default-features` | `13,465,904` | `12.84 MiB` | Baseline |
| **Standard (`team`)** | `--no-default-features --features team` | `14,104,104` | `13.45 MiB` | `+623.24 KiB` |
| **Custom (`custom`)** | `--no-default-features --features custom` | `14,566,984` | `13.89 MiB` | `+1.05 MiB` |
| **Custom + Hygiene** | `--no-default-features --features "custom,hygiene"` | `14,595,848` | `13.92 MiB` | `+1.08 MiB` (`+28.19 KiB` over `custom`) |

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
| `weave-core` (Standalone) | `8 / 8` (`0` FN) | `100.0%` | `7.46 ms` |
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
