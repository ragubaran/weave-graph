# Features

Everything beyond the deterministic core is a Cargo feature; only `lang-extended` is in Cargo's `default` set. There are two release tiers, **Standard** (`weave`, `--features team`) and **Custom** (`weave-custom`, `--features custom`). The table separates **Tier** (which prebuilt binary ships the feature) from **Default or Optional** (whether it is compiled into that tier's prebuilt binary or requires a from-source `--features` build). See [`docs/ARCHITECTURE.md`](../ARCHITECTURE.md) for the workspace crate layout.

| Feature | Tier | Default or Optional | Flag | Description |
| :--- | :--- | :--- | :--- | :--- |
| Core Engine | Standard, Custom | **Default** in every build | always compiled, including under `--no-default-features` | Core-language Tree-sitter indexing, CSR graph, incremental reindex, loopback MCP server, `weave query`, `weave blast` |
| `lang-extended` | Standard, Custom | **Default** in both (Cargo `default`) | `--no-default-features` removes it | 21 further Tree-sitter grammars (C#, Kotlin, Swift, Scala, Zig, Ruby, PHP, Bash, PowerShell, Lua, HTML, CSS, R, Elixir, Haskell, Dart, SQL, JSON, YAML, TOML, properties) and the query-based extractor behind 38 non-core `Language` variants |
| [`docs`](#docs) | Standard, Custom | **Default** in both (`team`) | `--features docs` only if built without `team`/`custom` | Markdown/Obsidian ingestion, wikilinks, backtick code rationales, JSON Canvas export |
| [`federation`](#federation) | Standard, Custom | **Default** in both (`team`) | `--features federation` only if built without `team`/`custom` | Multi-repo graph composition, cross-repo cycles, contract hashing & CI verification |
| [`fts`](#fts) | Standard, Custom | **Default** in both (`team`) | `--features fts` only if built without `team`/`custom` | BM25 full-text symbol search with AST synonym expansion (`weave search`) |
| [`vector`](#vector) | Standard, Custom | **Default** in both (`team`; implies `fts`) | `--features vector` only if built without `team`/`custom` | Vector embeddings with `sqlite-vec` virtual tables for semantic symbol retrieval |
| [`rbac`](#rbac) | Custom | **Default** in `weave-custom`; **Optional** (from-source) on Standard | `--features rbac` | Query-layer role-based masking, SCIM 2.0 provisioning server, IdP directory sync |
| [`policy-lint`](#policy-lint) | Custom | **Default** in `weave-custom`; **Optional** on Standard | `--features policy-lint` | YAML architectural boundaries, dependency linting, architectural drift analytics |
| [`otel`](#otel) | Custom | **Default** in `weave-custom`; **Optional** on Standard | `--features otel` | OTLP JSON trace import, node-level latency percentiles and error metrics |
| [`hub`](#hub) | Custom | **Default** in `weave-custom`; **Optional** on Standard | `--features hub` | Centralized snapshot registry, `weave sync pull/push`, delta sync, CI hydration |
| `hub-provenance` | Custom | **Default** in `weave-custom`; **Optional** on Standard | `--features hub-provenance` (implies `hub`) | HMAC/Ed25519 snapshot signing for hub sync |
| [`provenance`](#provenance) | Custom | **Default** in `weave-custom`; **Optional** on Standard | `--features provenance` | Optional note and document provenance primitives |
| [`notes`](#notes) | Standard, Custom | **Optional** — in neither prebuilt binary; add from source with `--features` | `--features notes` | Pinned symbol notes, ephemeral (24h TTL) and crystallized tiers, moniker reattachment |
| [`watch`](#watch) | Standard, Custom | **Default** in both (`team`) | `--features watch` only if built without `team`/`custom` | Auto-sync file watcher, debounce queue, blast-radius safety ceiling |
| [`viz`](#viz) | Standard, Custom | **Default** in both (`team`) | `--features viz` only if built without `team`/`custom` | Offline standalone HTML viewer, loopback static report server |
| [`slm`](#slm) | Standard, Custom | **Optional** — in neither prebuilt binary; add from source with `--features` | `--features slm` | Natural-language terminal query router (`weave ask`), model management (`weave slm`), and graph-delta changelog (`weave journal`) |
| `http-compression` | Standard, Custom | **Optional** — in neither prebuilt binary; add from source with `--features` | `--features http-compression` | MCP HTTP transport gzip negotiation |
| [`github-auth`](#github-token-identity) | Custom (hard dependency on `rbac`) | **Optional** even on `weave-custom` — not in its prebuilt binary | `--features github-auth` (pulls in `rbac` via Cargo feature unification) | GitHub API identity lookup from `WEAVE_GITHUB_TOKEN` |
| [`pr-review`](#pr-review) | Custom | **Default** in `weave-custom` | `--features pr-review` | Consolidated, risk-scored PR review artifact (`weave pr-review`) with severity/waive/fail-on, stacked branches, JSON/HTML output, and run history |
| [`hygiene`](#hygiene) | Standard, Custom | **Optional** — in neither prebuilt binary; add from source with `--features` | `--features hygiene` | Pluggable Tree-sitter AST + 40-dim SimHash code hygiene scorer (`weave hygiene`, `weave_hygiene`, `weave pr-review --hygiene`) |
| [`vector-bge`](#vector-bge) | Standard, Custom | **Optional** — in neither prebuilt binary; add from source with `--features` | `--features vector-bge` (implies `vector`) | Offline learned embeddings (`BAAI/bge-small-en-v1.5`) selected by `[vector] provider = "bge"`; `weave vector pull-bge-model` / `status` / `doctor` |
| [`python`](#python) | — (its own wheel, not a release tier) | N/A — its own build | `--features python` | PyO3 Python bindings wheel (`weave-graph-python`) for offline graph analytics |
| [`turso`](#turso) | — (not a `weave-graph-cli` feature at all) | N/A | Library crate only, no `--features` flag exists for it | Embedded libSQL `Storage` implementation; not available through `weave` commands |
| [`framework-routes`](#framework-routes) | Standard, Custom | **Default** in Custom (`custom`); **Optional** on Standard | `--features framework-routes` | Route/handler detection across Flask, Spring Boot, Axum, and Gin (`weave index`) |

### Feature Profiles (Cargo Bundles)

- **Core build profile** (`--no-default-features`, not a release tier): The 8-language core build measures **10,141,152 bytes (9.67 MiB)** on macOS and **13,386,032 bytes (12.77 MiB)** on Linux x86_64 (`scripts/verify_envelope.sh` / `scripts/profile_matrix.sh`, both under the `< 15 MB` / `< 15 MiB` budget); the `vector` profile is **9.77 MiB** on macOS / **12.92 MiB** on Linux. The 500k-symbol 80 MiB RSS budget **passes on Linux x86_64** (`2026-11-16`): `sqlite_mem_500k` peaks at **52 MiB**, Turso `mem_500k` at **55 MiB**, the 200-query MCP session at **13 MiB** (`3 ms/query`), and the full `weave init && weave index` CLI pipeline peaks at **57 MiB** (`<= 80 MiB`, `scripts/pipeline_rss.sh` exit code `0`, closing `PERF-G16` after replacing `ProjectIndex::by_short_name` with an interner + inline `first_candidate: Vec<u32>`; historical pre-fix sequence: `381 → 244 → 162 → 105–110 → 57 MiB`).
- **Standard tier (`weave`, `--features team`)**: `docs` + `federation` + `fts` (BM25 search) + `vector` (semantic search) + `viz` (offline HTML viewer) + `watch` (auto-sync file watcher). Multi-repo linking, contract checking, Markdown knowledge integration, code search, and visualization.
- **Custom tier (`weave-custom`, `--features custom`)** — a separate shipped artifact (**`44.95 MiB`** on Linux x86_64 as published, **`14.08 MiB`** when built with `--no-default-features`; the published `weave` is `44.50 MiB` / `13.63 MiB`), not a `weave init --mode` value: `team` + `hub` + `hub-provenance` + `provenance` + `rbac` + `otel` + `policy-lint` + `fts` + `vector` + `pr-review` + `framework-routes`. Enables the compiled enterprise governance and CI review suite.

---

## `docs`

Markdown/Obsidian ingestion: `weave index` additionally parses every
Markdown file, extracting wikilinks (`[[Note]]`, `[[Note#Section]]`),
frontmatter `tags`/`aliases`, and backtick code references. Wikilinks that
resolve to another indexed note become `LINKS_TO` edges; a backtick
reference that resolves to an indexed code symbol (e.g. `` `AuthService.verify()` ``)
becomes an `EXPLAINS_RATIONALE` edge — an unresolvable reference produces
no edge, never a dangling one. `.canvas` export (`weave report`) picks
these nodes up automatically — the exported JSON is schema-correct
[JSON Canvas](https://jsoncanvas.org), which Obsidian's Graph View (and
other zero-install canvas viewers) consumes natively. The repository's
schema test passes. Desktop rendering remains environment-dependent: the local
Obsidian bundle contains its executable and resources, but this host did not
provide an independent rendered-view confirmation.

## `federation`

Composes two or more already-indexed repos' subgraphs **locally, with no
network call** — `weave link repo-a repo-b`. Detects cross-repo dependency
cycles (Tarjan's SCC over the composed graph) and, alongside
`provenance`/contract-hashing, records each repo's exported-API contract
hash as the other's expectation for `weave check-contracts` to enforce in
CI. See [CLI Reference](cli-reference.md#weave-link-feature-federation) and
[Getting Started](getting-started.md#multiple-mode-several-local-repos-no-hosted-service).

## `provenance`

An optional `ProvenanceProvider` trait boundary for note/link provenance
(`attach(doc_id, commit_hash)` / `verify(...)`). `weave` ships a
`MockProvenanceProvider` and renders a `## Document Provenance` section in
`weave report` / a `doc_provenance` field in `weave export` whenever signed
links exist; it never attaches provenance itself. Core indexing, querying,
and MCP operation do not depend on any provenance service. If provenance is
enabled, Merkle/PKI signing is supplied by an external application such as
Lodestone Nexus (or another deployment-supplied provider) wired against this
trait; no signer or PKI implementation is a hard dependency of `weave`.

## `github-auth`

When enabled with `--features github-auth`, commands resolve
`WEAVE_GITHUB_TOKEN` through GitHub's authenticated-user API and use the
returned login and stable user ID as the query identity. Organization and
team memberships are also resolved into role markers for configured
`[rbac.github_org_roles]` and `[rbac.github_team_roles]` mappings. Invalid,
missing, or unreachable tokens fail closed to the normal anonymous/public
view. The token is never persisted or emitted in errors or MCP responses.
This is a GitHub token identity lookup only; it is not generic OAuth/OIDC,
SAML, or interactive SSO, and it requires outbound HTTPS access to GitHub.

## `notes`

Pin structured knowledge onto a graph symbol — an architecture decision, a
test-failure diagnosis, a "why this exists" rationale — so a later session
(human or AI agent) sees it without re-deriving it, via plain SQL, never an
embedding/retrieval layer.

```bash
weave note pin AuthService.verify "Rate-limited per RFC 6238 §3; do not remove the jitter."
weave note pin --keep --kind arch_decision PaymentQueue "Single-writer by design — see ADR-014."
weave note list
```

Two tiers: **ephemeral** (default, 24h TTL — a session scratchpad) and
**crystallized** (`--keep`, never expires, gets content-hash staleness
tracking: if the symbol's source changes non-trivially, `weave note list`
flags the note stale). Notes reattach by moniker across a reindex — a
purged-and-reinserted symbol keeps its notes; a genuinely deleted symbol's
notes are reported with an `orphaned` tag, never silently dropped. The MCP pair
`weave_pin_note` / `weave_recall_notes` exposes the same capability to AI
agents — see [MCP Integration](mcp-integration.md).

## `watch`

Automatic incremental reindexing on file save, with a blast-radius safety
gate. Two entry points share one engine: `weave index --watch` (foreground)
and a background thread inside `weave serve --mcp` (gated on
`[watch] enabled = true`).

A burst of file-change events debounces into exactly one reindex attempt
(`[watch] debounce_ms`, default 2000ms). Before reindexing, `weave` computes
the union of every changed file's transitive impact radius; below
`[watch] blast_radius_ceiling` (default 200 symbols) it auto-reindexes,
at or above it the change is **deferred** behind a visible marker instead —
`weave status` prints it, and every MCP tool response carries a warning
naming the pending files and blast-radius size, until you run
`weave index` manually. A reverted change that drops back under the
ceiling resumes auto-sync on its own. Files still inside the debounce
window (changed but not yet reindexed) are surfaced separately, both in
`weave status` and in MCP responses, so an agent can tell "still settling"
apart from "deferred, needs a manual index."

## `weave blast` (no feature flag — base CLI)

PR blast-radius comment mode: `weave blast --base main` diffs the current
branch against `main` (three-dot/merge-base, so it never blames a PR for
commits `main` picked up after the branch point), then renders a
markdown or JSON report of every symbol the diff touches transitively.
Touched symbols are the innermost ones overlapping a diff hunk when the
index was built at the PR head, else every symbol in a changed file. The
report folds by architectural module once the touched-symbol
count crosses the same ~200-node budget `weave report` uses. `weave`
itself never talks to GitHub; pipe the output into `gh pr comment` from
CI. Requires `fetch-depth: 0` in the CI checkout (a shallow clone fails
with a message naming the fix, not a confusing raw `git` error).

## `pr-review`

`weave pr-review --base <ref> [--format md|json] [--out <file>] [--fail-on
blocker|warning|info|never] [--waive <finding-id>]... [--reason <text>]`
(Custom tier only, part of the `custom` bundle, never `team`): reuses
`weave blast`'s own diff/traversal (`blast::compute`, now `pub(crate)`)
rather than re-deriving it, prepends a deterministic, fixed-threshold risk
header — `Low`/`Medium`/`High`/`Critical` — computed from the impacted-
symbol and exported-symbol-touched counts `weave blast` already produces,
then aggregates a consolidated findings list: an oversized-blast-radius
advisory, `check-contracts`-style contract drift against linked partners
(`federation`), `.weave/policy.yaml` boundary violations (`policy-lint`),
and `weave verify`'s phantom-symbol check scoped to the PR's changed
files — each gracefully absent when its prerequisite isn't configured.
`--format json` injects a `"risk"` string and a `"findings"` array
(`id`/`severity`/`annotation_level`/`message`/`waived`) alongside `weave
blast`'s existing JSON shape — a documented, stable contract for an
external LLM reviewer or a CI annotation step to consume. Verified
feature-isolated (`scripts/feature_isolation.sh pr-review`).

**Approved and fully built** (`impl.md` §13 Phase 11): all eleven milestones (P11.1–P11.11) are real and
tested, including stacked-branch (`--stack-base`) and multi-lane (`--lane`)
scoring, a static-HTML output (`--format html`, no server/network), an
opt-in remote-staleness check (`--check-remote`, one scoped `git fetch`),
and a queryable run history (`--history [<n>]`, `.weave/graph.db`'s
`pr_review_runs` table). Per-finding `blocker`/`warning`/`info` severity maps
to GitHub's own Checks API annotation levels; `--waive <finding-id> --reason
<text>` (repeatable) reuses this codebase's existing waiver shape (`weave
blast --skip`, `check-contracts --allow-drift`, `policy lint --waive`),
requiring the `"allow-drift"` RBAC role only when waiving a
`blocker`-severity finding; `--fail-on` (default `blocker`) controls the
command's exit code. Configuration lives in CLI flags and the CI pipeline,
never `.weave/config.toml`, by design.

## `weave hooks install`/`uninstall` (no feature flag — base CLI)

A local, offline `pre-push` git hook that runs `weave blast --base <base> || true`
(advisory) then `weave check-contracts --submodules` (the one contract-check
mode that safely no-ops when no submodules are registered) before a push
ever reaches CI — same checks, no network wait. `--base` defaults to the
detected default branch (`origin/HEAD`, else local `main`/`master`); an
explicit `--base <ref>` overrides it. Never overwrites or deletes a
`pre-push` hook it didn't install unless `--force` is passed to `install`.

## `viz`

An offline HTML viewer for `weave report`'s output — no server dependency
by default. `weave report --html` renders a standalone bundle (canvas JSON
embedded, rendered as SVG via vanilla JS) alongside the existing Markdown +
`.canvas` files; `weave viz` re-opens it, or (`[viz] report_type = "server"`)
serves it from a loopback-only (`127.0.0.1`) static file server with
path-traversal refused.

## `hub`

Centralized snapshot registry and client sync: `weave sync pull` hydrates the
graph for a commit (falling back to the hub's `latest` snapshot on request),
and `weave sync push` publishes the current snapshot (refuses off the default branch,
retries up to 3 times with backoff on a `409` conflict — `MAX_CONFLICT_RETRIES`,
`crates/weave-graph-cli/src/sync.rs`). Includes both the zero-dependency HTTP client
and the lightweight `weave-registry` standalone server daemon.

- **Fast CI Hydration**: Replaces cold 29-language source tree indexing with a snapshot download and atomic database swap — no re-parse of the whole tree.
- **Trunk Publication**: Automated post-merge webhook or CI step that builds and publishes canonical snapshots for master/main.
- **Deduplicated Storage**: Content-addressed snapshot storage with configurable per-repo retention limits.
- **Zero-Cloud Dependency**: Designed for private clouds, local VPCs, or self-hosted bare metal servers.
- **Transport Authentication**: `weave-registry --auth-token <token>` requires a matching `Authorization: Bearer` header on every request; unset by default (loopback-trust only). Client-side: `[hub] token` in `.weave/config.toml`.
- **Snapshot Verification (`hub-provenance`)**: `weave-registry --provenance-key-file <path> [--provenance-provider hmac|ed25519]` rejects a push whose `X-Weave-Signature` doesn't verify against that shared secret — `hmac` (default, >=32 bytes, HMAC-SHA-256) or `ed25519` (exactly 32 bytes, EdDSA, for interop with other open-source Ed25519 tooling) — the production verifiers have no default key or insecure fallback. Unset by default (pushes unverified, as before this existed).

## `slm`

The local-model feature is intentionally not described as a production
capability yet. Model selection, downloads, grounding, resource limits, and
quality evaluation remain open; see [`docs/issues.md`](../issues.md).

## `rbac`

Enterprise Role-Based Access Control enforcing code confidentiality and organizational boundaries:

- **Query-Layer Masking**: Enforces visibility directly inside the graph traversal and storage boundary. CLI queries (`weave query`), reports (`weave report`), exports (`weave export`), and MCP tools (`weave serve --mcp`) all inherit the identical security guard.
- **Role Scoping**: Only `"internal"` is special-cased — that identity sees everything. Every other role name (`engineer`, `admin`, `contractor`, or anything else) gets identical masked behavior: public API symbols visible, internal implementation redacted. There's no per-role permission grant beyond that one bit.
- **SCIM 2.0 Directory Server**: `weave rbac serve-scim` runs a loopback SCIM endpoint for generic subject/role provisioning and writes to `.weave/rbac-directory.toml`; optionally requires an `Authorization: Bearer <token>` (`[rbac.scim] token`) on every request. Vendor-specific SSO integration is not included.
- **Identity Invocation**: Global `--as <identity>` flag enables testing and auditing views for specific users or roles. `weave serve --mcp --require-as` (or `[rbac] require_identity = true`) refuses to start a session at all without one — for shared/multi-tenant deployments where an unmasked session by omission is unacceptable.
- **Waiver Gating**: `"allow-drift"` is the other special-cased role — it grants permission to waive a `check-contracts`/`blast` CI gate. Once granted to anyone, an identity-less waiver attempt is rejected outright.

## `policy-lint`

Declarative architectural boundary enforcement and drift detection:

- **Boundary Rules (`.weave/policy.yaml`)**: Define explicit `disallow` and `require` constraints between architectural layers (e.g., forbidding UI modules from importing database drivers directly).
- **CI Gate (`weave policy lint`)**: Evaluates the indexed graph against declared boundary rules, exiting non-zero on any violation to block offending pull requests.
- **Architectural Drift Analytics (`weave policy drift`)**: Uncovers structural decay over time, identifying dependency cycles (via Tarjan's SCC), orphaned files, and unreferenced internal symbols.
- **MCP tool (`weave_policy_lint`)**: exposes the same boundary evaluation to AI agents over MCP, masked through the session's bound identity — see [MCP Integration](mcp-integration.md).

## `otel`

Distributed trace span ingestion and graph latency overlay:

- **OTLP Trace Import**: `weave traces import <trace.json>` parses OpenTelemetry OTLP/JSON export files from Jaeger, Datadog, or OpenTelemetry Collector without requiring a live network collector.
- **Performance Graph Overlay**: Correlates runtime trace spans with static AST graph symbols (`code.function` or span names), tracking call frequencies, error rates, and latency percentiles (p50, p95, p99).
- **Latency Traversal Queries**: Query runtime performance directly through `weave query "latency(AuthService.verify)"` to detect performance regressions and bottleneck hot spots.

## `fts`

Fast, offline lexical code search using SQLite FTS5:

- **BM25 Ranking**: High-speed keyword matching over symbol names, doc comments, signatures, and file paths.
- **AST Synonym Expansion**: Automatically expands camelCase, snake_case, and language-specific conventions to maximize recall.
- **Zero-Network Execution**: Instant symbol lookups without embedding models or cloud dependencies via `weave search "<query>"`.

## `vector` (storage and retrieval; mock provider unless `vector-bge` is selected)

Semantic code retrieval over AST-bounded chunks:

- **Syntactic Chunking**: Breaks code strictly along AST definitions (functions, classes, traits) rather than arbitrary byte boundaries.
- **Vector Storage**: Integrated vector similarity search using `sqlite-vec` virtual tables. Index metadata records a model-plus-dimension fingerprint and rejects incompatible providers.
- **Deterministic hybrid ranking**: Semantic CLI/MCP results fuse lexical and vector candidate ranks with stable tie-breaking; this does not certify learned-model quality.
- **MCP tool (`weave_search_semantic`)**: exposes the same search to AI agents over MCP; a masked top hit is filtered out before the result is truncated to `limit`, never after, so it can't starve a visible runner-up out of a size-capped response — see [MCP Integration](mcp-integration.md).

## `vector-bge`

An optional learned embedding provider for `vector`: `BAAI/bge-small-en-v1.5` (384-dim, `[CLS]`-pooled, L2-normalized), run fully offline on CPU. Not in either prebuilt binary; build with `--features team,vector-bge` or `--features custom,vector-bge` (`+1.49 MiB` on the 8-language `team` build).

- **Model install**: `weave vector pull-bge-model --sha256-config <digest> --sha256-tokenizer <digest> --sha256-model <digest>` downloads the three files and refuses any whose sha256 doesn't match the digest you supply. No checksum is hardcoded in the binary. `weave vector status` reports whether the files are present.
- **Selection**: set `[vector] provider = "bge"` in `.weave/config.toml`. `weave index`, `weave search --semantic`, and MCP `weave_search_semantic` then all use BGE. The index stores a fingerprint of the exact model, so querying with a different model is rejected instead of returning wrong results.
- **Quality gate**: `weave vector doctor` ranks a fixed 10-snippet corpus against 6 held-out queries and reports `Recall@3`/`nDCG@3`; the real weights score `100%` / `1.000`. The corpus topics barely overlap, so a non-semantic hash provider also passes. A PASS shows BGE separates distinct topics, not that it handles close paraphrases.
- **Cost**: embedding is CPU-only. Indexing this repository's `crates/` (`1,259` chunks) took `2,894.8 s` with BGE vs. about `2 s` with the mock provider. Measurements are in [`performancev2.md`](../performancev2.md) §4.

## `turso` (library-only, not available in any CLI build)

An alternate `Storage` backend on embedded libSQL, implementing the exact
same trait as the default `rusqlite` backend (same schema, same
migrations, same transaction discipline) — real, tested code
(`crates/weave-graph-store-turso`), but not wired into any CLI build.

- **Not available in any `weave` command**: `weave-graph-cli` does not
  depend on `weave-graph-store-turso` and has no `turso` feature. Every
  CLI build — default, `--features custom`, `--features vector` — uses
  `SqliteStorage` exclusively. `TursoStorage` is usable only as a library
  from external Rust code that depends on `weave-graph-store-turso` directly.
  There is no `[storage.turso]` config table and no CLI flag to select a backend.
- **Integration status**: deferred until Turso ships a full-feature release
  and gains adoption. A future CLI selector also requires a deliberate build
  and distribution design (separate binary or build-matrix change), plus
  compatibility, performance, and recovery
  tests. It is not a supported runtime configuration today.

## `framework-routes`

A route/handler detection pilot across four frameworks — Flask (Python),
Spring Boot (Java), Axum (Rust), and Gin (Go) — forwarded into the CLI as
a standalone opt-in feature, deliberately not in `team`, `custom`, or
`default` (`impl.md` P10.8: a scoped pilot, not a general product surface
yet). All four emit the same `route`-kind symbol plus a structural edge
from the route to its handler, reusing the existing generic
structural-edge resolution path — no new traversal, and the decorated/
wrapped handler is still indexed and its own calls still collected, in
every framework.

- **Flask** (`@app.route("/path")`/`@app.get/post/put/delete/patch("/path")`):
  only tagged when the decorator's receiver was itself assigned from
  `Flask(...)`/`Blueprint(...)` (module scope) — an arbitrary `@x.get(...)`
  on an unrelated object is never mistaken for a route. Route paths are
  read via tree-sitter's own `string_content` nodes, not a raw-text
  quote-trim, so `r"..."`/`f"..."`/`b"..."`-prefixed literals resolve
  correctly; an f-string with real `{interpolation}` is correctly left
  undetected rather than guessed at.
- **Spring Boot** (`@GetMapping`/`@PostMapping`/`@PutMapping`/
  `@DeleteMapping`/`@PatchMapping`, and `@RequestMapping` with or without
  an explicit `method = RequestMethod.X`): only tagged inside a class
  itself annotated `@RestController`/`@Controller`. **Known gap**: a
  class-level `@RequestMapping` base path isn't composed with the
  method-level path, so the recorded route can be missing a real prefix
  (e.g. recording `/users` when the reachable path is `/api/v1/users`).
- **Axum** (`.route("/path", get(handler))` builder calls, any of
  `get`/`post`/`put`/`delete`/`patch`): only tagged when the receiver
  chain traces back to a literal `Router::new()`/`<crate>::Router::new()`
  call. **Known gaps**: a `let`-bound router reused across separate
  statements isn't traced, and only the first hop of a composed call like
  `get(h1).post(h2)` as the second argument is detected.
- **Gin** (`r.GET("/path", handler)`, any of `GET`/`POST`/`PUT`/`DELETE`/
  `PATCH`): only tagged when the receiver was itself short-var-declared
  from `gin.Default()`/`gin.New()`. **Known gaps**: `r.Group(...)`
  sub-routers aren't traced, and only the first hop of a chained
  statement like `r.GET(...).POST(...)` is detected.
- **Enabling it**: `cargo build --features framework-routes` (or add it to
  a custom feature list). Not available in either prebuilt `weave`/
  `weave-custom` binary — build from source to use it.
- **Scope**: these four frameworks/languages only, one call/decorator
  shape each. Every "known gap" above degrades to a missing route, never
  a wrong one — none of them guess at a value they can't statically read.

## `python`

PyO3 bindings (`weave-graph-python`, `pip install`-able as a `maturin`-built
wheel) exposing the same query surface the CLI uses —
`get_node`/`get_edges`/`query_path`/`impact_radius`/`trace_calls` — to a
Python script. The wheel is a **genuinely separate build artifact**: the
native `weave` binary has zero dependency on this crate, and compiling it
into the workspace doesn't change the native binary's size or behavior at
all.

Build the wheel with [`maturin`](https://www.maturin.rs/) — **not** plain
`cargo build`:

```bash
pip install maturin
cd crates/weave-graph-python
maturin build --release --features python
pip install ../../target/wheels/weave_graph-*.whl
```

`cargo build -p weave-graph-python` (or `cargo test` on it) will **fail to
link** with undefined `_Py*` symbol errors, regardless of which Python
interpreter is on your `PATH` or whether `PYO3_PYTHON` is set — this is
expected, not a misconfiguration. The crate's `rlib` target (needed for a
plain `cargo build`) genuinely requires linking against a real
`libpython`; the wheel's `extension-module` build defers that linking to
the host interpreter at import time instead, which only `maturin build`
sets up correctly. Always go through `maturin`.

```python
import weave_graph
g = weave_graph.WeaveGraph(".weave/graph.db")
print(g.impact_radius("AuthService.verify"))
```

## MCP live reload (base MCP tier, no feature flag)

`weave serve --mcp` detects when a _different_ process (a manual
`weave index`, or the `watch` background thread) has rewritten the active
database out from under it, and transparently closes and reopens its
connection before answering the next request — bounded to a cheap `stat()`
check roughly every 500ms so the fast path's latency floor is untouched
between reindexes. Without this, a long-lived MCP session would keep
answering from an increasingly stale snapshot indefinitely.

## MCP token budgeting (base MCP tier, no feature flag)

All four core MCP tools (`weave_repo_map`, `weave_file_api`,
`weave_trace_calls`, `weave_impact_radius`) accept an optional
`max_tokens` parameter. When the full-detail response would exceed it,
each tool sheds to a coarser tier — module summary → file boundaries →
symbol-level detail — instead of returning an unbounded blob (e.g. a
hub symbol's full impact radius on a large repo). Omitting `max_tokens`
returns exactly today's behavior; no existing caller needs to change. See [MCP Integration](mcp-integration.md) for the full tool list and schemas.

## `hygiene`

Pluggable code hygiene analysis (`--features hygiene`, `+28.19 KiB` binary delta on Linux x86_64) built on `weave-graph-core::hygiene::HygieneAnalyzer` and `weave-graph-parse::hygiene::AstHygieneAnalyzer`. Evaluates Tree-sitter AST metrics (swallowed errors, deep nesting, oversized functions, magic constants) and 40-dimensional SimHash duplicate-block detection, joining findings (`squiggles`) onto indexed graph symbols with query-layer RBAC enforcement:
- **CLI**: `weave hygiene [--file <path>] [--threshold <0.0..1.0>] [--fail-below <score>] [--format text|json]`
- **MCP**: `weave_hygiene` (`path`, optional `source`, `threshold`)
- **PR Review**: `weave pr-review --hygiene` escalates hygiene findings inside exported touched symbols.
