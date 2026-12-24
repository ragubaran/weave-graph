# CLI Reference

Every command in Weave Graph is a `clap` subcommand with unified argument parsing. Commands always show up in `weave --help`, even when a specific Cargo feature is not compiled in. If you invoke a command requiring an uncompiled feature, `weave` exits cleanly with a helpful error:

```text
Error: `<command>` requires the `<feature>` feature, which is not compiled into this binary.
Rebuild with `--features <feature>`, or install the prebuilt `weave` / `weave-custom` variant.
```

---

## Always Available (Standard and Custom — No Features Required)

These commands execute deterministically with zero network calls and zero LLMs.
The <15 MB target applies only to an explicitly built
`--no-default-features` core artifact; the complete 500k-symbol RSS gate is
not yet release-certified.

### `weave init`

Initializes the repository for Weave Graph intelligence, registers the MCP server configuration for AI coding agents, and configures version control / search ignore rules.

```bash
weave init [--mode single|multiple]
```

- `--mode single` _(default)_: Configures single-repository indexing in `.weave/config.toml`.
- `--mode multiple`: Scaffolds a multi-repo `[federation]` configuration and CI cache templates.
- `--mode` is a `clap::ValueEnum` (`InitMode`) accepting `single` or `multiple` (`weave init` always initializes the current working directory).

#### Actions Performed by `weave init`

1. **Scaffolds `.weave/config.toml`**:
   Writes the initial repository configuration specifying runtime mode (`single` or `multiple`), setting up indexing policies and optional federation/storage sections.
2. **Auto-Registers MCP in `.mcp.json`**:
   Provisions or merges into `.mcp.json` at the repository root, adding the Weave MCP server:
   ```json
   {
     "mcpServers": {
       "weave": {
         "command": "weave",
         "args": ["serve", "--mcp"]
       }
     }
   }
   ```

   - **Non-destructive & Merging**: If `.mcp.json` already exists (e.g. configuring `filesystem` or custom servers), existing servers and properties are preserved.
   - **Zero-Config Agent Support**: Supported out of the box by Claude Code, Cursor, Windsurf, Google Antigravity, Gemini Code Assist, GitHub Copilot, Codex, OpenCode, Hermes Agent, and Kiro.
3. **Smart Ignore File Management (`.gitignore` & `.ignore`)**:
   - Ensures runtime databases, locks, and rebuild staging swap files (`.weave/*`) are excluded from Git commits and fast searchers like `ripgrep`, while `.weave/config.toml` remains tracked and committable in version control.
   - Intelligently manages ignore rules:
     - For `.gitignore`: Configures `.weave/*` and `!.weave/config.toml`. If an existing `.gitignore` had a blanket `.weave/` or `.weave`, it is automatically converted so `config.toml` is not suppressed by directory exclusion.
     - For `.ignore`: If present (consulted by `ripgrep` before `.gitignore`), configures `!.weave/`, `.weave/*`, and `!.weave/config.toml` so `ripgrep` searches `config.toml` without scanning binary database files.
     - If neither exists, creates `.gitignore` with `.weave/*` and `!.weave/config.toml` by default.
   - Idempotent: safe to run multiple times without duplicating ignore entries.

### `weave index`

Builds or updates the SQLite code intelligence graph (`.weave/graph.db`) using the Tree-sitter languages compiled into the selected build.

```bash
weave index [--path <dir>] [--incremental] [--watch]
```

- `--path <dir>`: Root path of the repository to index _(default: `.`)_.
- `--incremental`: Touches only modified files since the last indexing cycle. Automatically falls back to a clean full rebuild above a 10% modified-file ratio (never below 100 modified files) — a fixed default, not a `.weave/config.toml` key.
- `--watch` _(feature: `watch`)_: Runs in the foreground, debouncing file edits and checking impact blast radius before reindexing.

Every run also stamps `.weave/extractor_version`. If it doesn't match the running binary's parsing/extraction logic version, `weave index` forces a full rebuild on your next run regardless of `--incremental` or an unchanged commit — a parser/extractor fix can make previously indexed data stale without changing any file's content, something a git diff can't see on its own. This only fires right after a `weave` upgrade that changed extraction logic; it's silent and automatic otherwise.

### `weave status`

Summarizes the indexed graph and pending workspace markers.

```bash
weave status [--path <dir>]
```

Displays total file count, symbol count, edge count, database size, and any deferred reindex markers.

### `weave serve`

Launches the Model Context Protocol (MCP) server for AI coding assistants (Claude Code, Cursor, Windsurf, Gemini).

```bash
weave serve --mcp [--transport stdio|http] [--host <addr>] [--port <port>] [--allow-remote] [--require-as]
```

- `--mcp`: Starts the MCP server protocol loop.
- `--transport stdio|http`: Communication channel _(default: `stdio`)_.
- `--host <addr>`: Bind address for HTTP transport _(default: `127.0.0.1`)_.
- `--port <port>`: Port for HTTP transport _(default: `8080`)_.
- `--allow-remote`: Explicit opt-in flag required to bind non-loopback addresses. MCP exposes raw code AST structure and is loopback-restricted by default.
- `--require-as` _(feature: `rbac`)_: Refuses to start the server at all if `--as <subject>` is omitted — for a shared/multi-tenant deployment where an unmasked session by omission is unacceptable. `.weave/config.toml`'s `[rbac] require_identity = true` does the same, repo-wide. Every other RBAC-gated command's own "no `--as` == unmasked" default is unaffected.

### `weave query`

Executes an exact graph traversal expression against the active index.

```bash
weave query "<expression>" [--path <dir>]
```

Supported expression forms:

- `callers(<symbol>)`: Finds direct inbound callers of a function or method.
- `callees(<symbol>)`: Finds direct outbound functions called by this symbol.
- `impact(<symbol>)`: Computes the transitive multi-hop blast radius.
- `path(<source>, <target>)`: Computes the shortest call chain between two symbols.
- `latency(<symbol>)` _(feature: `otel`)_: Displays runtime latency percentiles (p50, p95, p99) and error rate.

`callers()`/`callees()`/`impact()` accept space-separated filters appended after the call: `path:<prefix>` (require), `path:!<prefix>` (exclude — composable with `path:`, e.g. `impact(foo) path:src path:!tests`), `lang:<language>`, `kind:<node-kind>`, `visibility:public|private`. `callers()` additionally accepts `edge:<kind>` and `precise:true|false` (drops heuristically-resolved edges).

### `weave export`

Exports a symbol's N-hop neighborhood as structured JSON.

```bash
weave export --symbol <name> [--depth <n>] [--path <dir>]
```

- `--symbol <name>`: Target symbol to export.
- `--depth <n>`: Traversal depth hops _(default: `2`)_.

### `weave blast`

PR blast-radius analysis comparing branch changes against a base commit.

```bash
weave blast --base <ref> [--format md|json] [--out <file>] [--depth <n>] [--direction callers|callees|both] [--skip --reason <text>] [--path <dir>]
```

- `--base <ref>`: Git reference to diff against using three-dot merge-base (e.g. `main` or `origin/main`).
- `--format md|json`: Output format _(default: `md`)_.
- `--out <file>`: Writes report to a file instead of stdout (ideal for `gh pr comment`).
- `--depth <n>`: Maximum transitive hops to trace from touched symbols _(default: `2`)_.
- `--direction callers|callees|both`: Direction to walk _(default: `callers`)_.
- **Precision**: when `.weave/last_indexed_sha` equals the resolved `head` commit, only symbols overlapping a changed diff hunk count as touched. Of nested symbols, only the innermost counts: editing a method doesn't touch its whole class. Otherwise, and for any changed file with uncommitted edits or no parseable hunks, every symbol in the file counts. The footer and the JSON `precision` field (`"hunk"` or `"file"`) say which mode applied. The markdown lists at most 20 changed files and 20 members per folded module; JSON keeps every entry.
- `--skip`: Waives the blast-radius computation entirely (`impl.md` M3.10) — requires `--reason <text>`; emits a warning banner + a Waiver Notice in the output and exits `0`. `WEAVE_SKIP_BLAST=1` does the same via CI env var (no `--reason` required — the env var itself is the audit trail). With `--features rbac` and a bound `--as <subject>`, the identity must hold the `"allow-drift"` role or the waiver is refused. **Omitting `--as` entirely** is only unrestricted when this repo's `[rbac.users]` config grants `"allow-drift"` to nobody; if it grants that role to anyone, an identity-less waiver is refused outright (`Use --as <subject> to authenticate`) — see `weave check-contracts` below for the same rule.

### `weave hooks install` / `weave hooks uninstall`

Writes (or removes) a local, offline `pre-push` git hook that runs `weave blast` and `weave check-contracts --submodules` before a push ever reaches CI — no network wait, no Cargo feature required.

```bash
weave hooks install [--base <ref>] [--force] [--path <dir>]
weave hooks uninstall [--path <dir>]
```

- `--base <ref>`: Ref the installed hook passes to `weave blast --base`. Defaults to the detected default branch (`origin/HEAD` if a remote is configured, else local `main`/`master`); if neither can be detected, `install` fails with a clear error asking for `--base` explicitly.
- `--force`: Overwrites a pre-existing `pre-push` hook that wasn't installed by this command. Without it, `install` refuses to touch a foreign hook.
- The installed hook runs `weave blast --base <base> || true` (advisory — never blocks a push) followed by `weave check-contracts --submodules` (the one contract-check mode that safely no-ops when no submodules are registered, so the default hook never blocks a push on a repo that never configured federation).
- `uninstall` only removes a hook it installed (detected via an embedded marker comment); a foreign hook, or nothing installed at all, is left untouched.

### `weave report`

Generates architectural summary reports and visualization artifacts.

```bash
weave report [--path <dir>] [--html] [--open]
```

- Produces `WEAVE_REPORT.md` and a native JSON Canvas (`.canvas`) file compatible with Obsidian.
- `--html` _(feature: `viz`)_: Emits a standalone, zero-dependency offline SVG/HTML viewer bundle.
- `--open` _(feature: `viz`)_: Opens the generated HTML bundle directly in the default browser.

### `weave config`

Inspects or modifies scalar configuration keys in `.weave/config.toml`.

```bash
weave config set <key> <value> [--path <dir>]
weave config get <key> [--path <dir>]
```

- Examples: `weave config set storage.home ~/.weave/vault`, `weave config get federation.staleness_policy`.

### `weave import-scip`

Imports compiler-precise cross-file call and reference edges from an existing `.scip` protobuf index into `.weave/graph.db` using a zero-dependency wire decoder (no bundled language server required).

```bash
weave import-scip <scip-file> [--path <dir>]
```

---

## Standard Tier (`weave`, `--features team` = `docs` + `federation` + `fts` + `vector` + `viz` + `watch`)

Enables cross-repository composition and Markdown knowledge graphs without network calls or central servers.

### `weave link`

Composes two local repository subgraphs into a federated code graph.

```bash
weave link [repo-a] [repo-b]
```

- Discovers cross-repo dependencies, runs Tarjan's SCC to detect multi-repo cycles, and records cryptographic API contract hashes.
- If only one repository is specified, resolves the second from `[federation] linked_repos` in `.weave/config.toml`.

### `weave query-federated`

Executes queries across the composed multi-repo graph created by `weave link`.

```bash
weave query-federated <repo-a> <repo-b> "<expression>"
```

- Traverses call edges seamlessly across repository boundaries.

### `weave report-federated`

Generates a unified `.canvas` architecture map spanning multiple linked repositories.

```bash
weave report-federated <repo-a> <repo-b> [--out <file>]
```

### `weave check-contracts`

Validates public API contracts between linked repositories in CI pipelines.

```bash
weave check-contracts [--diff] [--scoped] [--submodules] [--allow-drift | --allow-drift-for <repo>] [--warn-only] [--reason <text>] [--path <dir>]
```

- `--diff`: Displays symbol-level added, modified, and removed breakdown upon contract divergence.
- `--scoped`: Enforces failure only for symbols actually imported by the consuming repository, ignoring untouched provider exports.
- `--submodules`: Reports each registered Git submodule's verification state instead of the linked-repo federation check above — a distinct check, not a modifier on the others.
- Controlled by `[federation] staleness_policy` (`warn`, `strict`, `ignore`).
- `--allow-drift`: Waives drift across every linked repo (`impl.md` M3.10); `--allow-drift-for <repo>` waives just one named peer. Both require `--reason <text>`; a waived repo's drift is still reported but never fails the exit code.
- `--warn-only`: Downgrades a `strict`-policy failure to advisory (never hides _which_ repos drifted) — no `--reason` needed, since it doesn't waive anything, just softens the exit code.
- CI env-var equivalents (no `--reason` required — the env var is its own audit trail): `WEAVE_SKIP_CONTRACTS=1` skips the check entirely; `WEAVE_STALENESS_POLICY_OVERRIDE=warn|ignore` overrides the configured policy; `WEAVE_ALLOW_DRIFT_REPOS=repo-a,repo-b` waives specific repos.
- With `--features rbac` and a bound `--as <subject>`, any of the above waivers require the identity to hold the `"allow-drift"` role, or they're refused. **Omitting `--as`** behaves like a non-`rbac` build (unrestricted) _unless_ this repo's own `[rbac.users]` config already grants `"allow-drift"` to someone — in that case an anonymous waiver is rejected outright, so a repo that opted into role-gated waivers can't be bypassed by simply dropping `--as`. A repo that never configured `allow-drift` for anyone sees no change.

### `weave verify` (feature: `federation`)

Deterministic pre-flight check for phantom symbols (calls/references with no matching indexed symbol) before an edit is presented, plus submodule-relevant checks (the same phantom-symbol check `weave_verify`'s MCP tool exposes, but with local `git` subprocess access for the submodule/staleness checks the MCP handler doesn't have).

```bash
weave verify [--file <path>] [--range <start:end>] [--submodules] [--format text|json] [--path <dir>]
```

- `--file <path>`: Scope to one indexed file (relative path, as stored in the graph). Omitting it checks every indexed file.
- `--range <start:end>`: Line range within `--file`, e.g. `"100:180"` — requires `--file`.
- `--submodules`: Only run submodule-relevant checks (encapsulation + stale references), skipping the phantom-symbol scan.
- `--format text|json` _(default: `text`)_.
- **`.weave/contracts.yml`** (optional; absent means every check runs at its most-verifying default) configures `submodules.*`, `ai.phantom_symbols.*`, `ai.invariants.*` (`reject_undocumented_unsafe`, `reject_library_panics`, `reject_allow_attributes`, `reject_doc_citations_in_code`, `reject_secret_patterns`), and `required_guards` (`{symbol, allowed_callers}` direct-caller allowlists using `<path>#<symbol>` monikers, parsed when `policy-lint` is compiled in).

### `weave plan-migration`

Generates a cross-repo migration plan for a deprecated or modified symbol.

```bash
weave plan-migration <symbol> [--path <dir>]
```

- Identifies every file, line, and downstream consumer across all linked repositories requiring updates (`<symbol>` is a positional argument, e.g. `weave plan-migration AuthService.verify`).

### `weave search` (feature: `fts` / `vector`)

Performs lexical BM25 search, or optional vector similarity search when
`--semantic` is selected. Semantic mode deterministically fuses bounded
lexical and vector candidate ranks; learned semantic quality is not
release-certified.

```bash
weave search "<query>" [--limit <n>] [--semantic] [--path <dir>]
```

- `--semantic` _(feature: `vector`)_: Activates the optional `sqlite-vec`
  similarity path. The current provider is deterministic mock groundwork; do
  not interpret results as learned BGE relevance.

### `weave index --watch` (feature: `watch`)

Watches the local filesystem for changes, debouncing rapid edits into atomic incremental updates.

```bash
weave index --watch [--path <dir>]
```

- If an edit's transitive blast radius exceeds `blast_radius_ceiling`, the reindex is deferred behind a safety marker until manually triggered.

### `weave viz` (feature: `viz`)

Opens or serves the interactive architectural graph viewer.

```bash
weave viz [--open <bool>] [--port <port>] [--path <dir>]
```

- Operates in static `file://` mode or local HTTP server mode (`[viz] report_type = "server"`).

---

## Optional Add-Ons (`notes`, `slm`, `hygiene`; layer onto either tier from source)

Captures developer knowledge and enhances code-hygiene review. `framework-routes` (route/handler extraction for Flask, Spring Boot, Axum, and Gin, folded transparently into `weave index` with no dedicated flag) is also a standalone opt-in here on Standard — it ships by default on Custom (below).

### `weave note pin` & `weave note list` (feature: `notes`)

Pins persistent architectural decisions or debugging notes directly to graph symbols.

```bash
weave note pin [--keep] [--kind <category>] <symbol> <text> [--path <dir>]
weave note list [--path <dir>]
```

- Ephemeral by default (24-hour TTL).
- `--keep`: Crystallizes the note (never expires; tracked via content hash staleness).
- Automatically reattached across reindexing via monikers. If a symbol is deleted, the note is marked as `[orphaned]` rather than deleted.

### `weave ask`, `weave slm`, `weave journal` (feature: `slm`)

Terminal natural-language query routing and local SLM management.

```bash
weave ask "<natural language question>" [--dry-run] [--json] [--path <dir>]
weave slm pull <model> --sha256 <digest>
weave slm list
weave slm doctor
weave slm review-rules [--confirm <idx>] [--reject <idx>] [--path <dir>]
weave journal [--since <ref>] [--path <dir>]
```

### `weave vector` (opt-in feature: `vector-bge`)

Downloads and reports on the offline `BAAI/bge-small-en-v1.5` embedding provider's local files; selecting it still requires setting `[vector] provider = "bge"` in `.weave/config.toml` (§11 in the Configuration Reference). Once selected, `weave index`, `weave search --semantic`, and the MCP `weave_search_semantic` tool all use it.

`vector-bge` is not in the prebuilt `weave`/`weave-custom` archives. Build from source with `--features team,vector-bge` (or `custom,vector-bge`); it adds `+1.49 MiB` to the 8-language `team` binary. Embedding runs on CPU, so indexing with BGE is much slower than structural/FTS indexing (`2,894.8 s` for this repository's `1,259` chunks; see `docs/performancev2.md` §4).

```bash
weave vector pull-bge-model --sha256-config <digest> --sha256-tokenizer <digest> --sha256-model <digest>
weave vector status
weave vector doctor
```

- Each of the three files (`config.json`, `tokenizer.json`, `model.safetensors`) is downloaded only after its own explicit `--sha256-*` checksum is supplied — unverified weights are refused, same discipline as `weave slm pull`.
- `weave vector doctor` runs the held-out code `Recall@3`/`nDCG@3` quality gate against the downloaded model (a fixed, synthetic query/snippet corpus, not this repo's own source), printing a PASS/FAIL report and exiting non-zero on failure.

### `weave hygiene` (feature: `hygiene`)

Evaluates Tree-sitter AST code-hygiene metrics and 40-dimensional SimHash duplicate-block detection, attributing findings (`squiggles`) to indexed symbols.

```bash
weave hygiene [--file <path>] [--threshold <0.0..1.0>] [--fail-below <score>] [--format text|json] [--path <dir>]
```

---

## Custom Tier (`weave-custom`, `--features custom`, which also bundles `framework-routes`)

Enterprise capabilities for centralized deployment, security boundaries, telemetry, and CI acceleration.

### Global RBAC Identity: `--as <subject>` (feature: `rbac`)

A global flag, threaded into every one of: `query`, `report`, `export`, `search`, `serve --mcp`, `policy lint`, `policy drift`, `blast`, and `check-contracts`:

```bash
weave --as <subject> query "callers(PaymentGateway.charge)"
weave --as <subject> serve --mcp
```

For `query`/`report`/`export`/`search`/`serve --mcp`/`policy lint`/`policy drift`, this enforces query-layer masking based on roles resolved from `.weave/config.toml`'s `[rbac.users]` (overlaid with the SCIM directory). For `blast`/`check-contracts`, `--as` instead gates _waiver permission_ (`impl.md` M3.10, see above) — a different use of the same flag: it checks whether the identity holds `"allow-drift"`, not what it can see.

### `weave rbac serve-scim` (feature: `rbac`)

Runs the loopback SCIM 2.0 provisioning endpoint for enterprise IdP synchronization.

```bash
weave rbac serve-scim [--port <port>] [--path <dir>]
```

- `--port <port>` _(default: `9292`)_.
- Generic SCIM 2.0 (`POST /` provision, `DELETE /{subject}` deprovision, `POST /sync` refresh) — any SCIM-capable IdP can push to it. GitHub token identity is a separate optional `github-auth` feature, not part of this SCIM endpoint.
- Writes identities and roles to `.weave/rbac-directory.toml`.

### `weave policy lint` & `weave policy drift` (feature: `policy-lint`)

Enforces architectural layering rules defined in `.weave/policy.yaml`.

```bash
weave policy lint [--path <dir>] [--fail-on-masked] [--waive <id>]... [--reason <text>] [--federated]
weave policy drift [--path <dir>]
```

- `lint`: Evaluates `disallow` and `require` boundary rules. Exits non-zero on violations to gate CI builds.
  - `--fail-on-masked`: Fails the lint if any edges were masked by RBAC — a masked edge could be hiding a real violation from this identity's view.
  - `--waive <id>`: Waives one violation by rule id (`"<kind>:<from>-><to>"`, as printed); repeatable. Requires `--reason`, and (with `--features rbac` and a bound `--as`) the `"allow-drift"` role — same gate as `weave check-contracts`/`weave blast`.
  - `--reason <text>`: Mandatory audit reason when `--waive` is passed.
  - `--federated` _(feature: `federation`)_: Lints across every `[federation] linked_repos` peer instead of just `path`.
- `drift`: Analyzes structural divergence, detecting architectural dependency cycles and orphaned files.

### `weave traces import` (feature: `otel`)

Ingests OpenTelemetry OTLP JSON trace exports and overlays runtime metrics onto graph nodes.

```bash
weave traces import <file.json> [--path <dir>]
```

- Correlates trace spans with static code symbols.
- Enables latency and error queries via `weave query "latency(<symbol>)"`.

### `weave sync pull` & `weave sync push` (feature: `hub`)

Synchronizes graph snapshots with a centralized `weave-registry` server.

```bash
weave sync pull [--commit <sha>] [--fallback-latest] [--path <dir>]
weave sync push [--signature <sig> | --provenance-key-file <path> [--provenance-provider hmac|ed25519]] [--path <dir>]
```

- `pull`: Hydrates the exact graph snapshot for a commit via atomic file swap, bypassing cold source parsing in CI runners.
- `push`: Publishes a canonical graph snapshot from trunk branches upon merge. `--signature <hex>` carries a precomputed signature. With `hub-provenance`, `--provenance-key-file <path>` instead reads a secret and computes a signature locally; the two flags are mutually exclusive. `--provenance-provider` selects the scheme: `hmac` (default, key >= 32 bytes, HMAC-SHA-256) or `ed25519` (key exactly 32 bytes, EdDSA). A registry started with its own matching `--provenance-key-file`/`--provenance-provider` verifies the signature before commit — both sides must use the same provider. An unconfigured registry accepts unsigned snapshots.

### `weave pr-review` (feature: `pr-review`, Custom tier)

Risk-scored, consolidated PR review artifact (`impl.md` §13 Phase 11 — all eleven milestones done): reuses `weave blast`'s own diff/traversal for a deterministic risk header, then aggregates `check-contracts`-style contract drift, `policy lint` violations, and `weave verify`'s phantom-symbol check into one severity-ranked findings list.

```bash
weave pr-review --base <ref> [--format md|json|html] [--out <file>] [--depth <n>] [--direction callers|callees|both] [--fail-on blocker|warning|info|never] [--waive <finding-id>]... [--reason <text>] [--stack-base <ref>|auto] [--lane <ref>]... [--check-remote] [--hygiene] [--history [<n>]] [--path <dir>]
```

- `--base <ref>`, `--format` (now including `html`), `--out`, `--depth`, `--direction`: identical to `weave blast` above (same underlying `blast::compute`). `--base` is required unless `--history` is passed.
- `--format html`: renders the exact same content as `--format md` into one self-contained static HTML file — no server, no browser auto-launch, no network call.
- `--check-remote`: opt-in only (no network call without this flag) — runs a single scoped `git fetch origin <base>` (only `<base>`'s new commits arrive, nothing of this branch's own diff crosses the wire) and flags the report if the local `--base` is behind (`"stale_base": true` + `"stale_base_commits_behind": N` in JSON; a markdown/HTML banner).
- `--hygiene` (feature: `hygiene`): runs the AST + SimHash code-hygiene scorer over changed files and folds its squiggle findings into the same severity-ranked list, each id prefixed `hygiene-`.
- `--history [<n>]` (default 20 when passed with no value): lists past `weave pr-review` runs read-only, newest first, from `.weave/graph.db`, instead of scoring a new one — skips `--base` and all diff/git work entirely.
- `--fail-on <blocker|warning|info|never>` _(default: `blocker`)_: minimum finding severity that exits non-zero. `never` never fails the command regardless of findings.
- `--waive <finding-id>` (repeatable) + `--reason <text>` (mandatory once `--waive` is passed): marks a finding waived by its exact printed id (e.g. `policy:disallow:src/ui->src/db`, `oversized-blast-radius`, `contract:<provider-label>`) — reuses the same waiver mechanism as `weave blast --skip`/`check-contracts --allow-drift`/`policy lint --waive`. Waiving a `blocker`-severity finding requires the `"allow-drift"` RBAC role when `--features rbac` is compiled in and `[rbac.users]` grants that role to anyone (see `--as <subject>` under `weave blast` above); waiving `warning`/`info` findings never requires RBAC.
- `--stack-base <ref>` (or `--stack-base auto`): scores *this branch's own diff* against a stacked-branch parent ref instead of `--base` — so a branch partway through a stack isn't blamed for its earlier siblings' changes too. `--base` is still used for an additional "Stack context" section (markdown) / `stack_base` + `cumulative` fields (JSON) showing the cumulative diff to the true merge target. `auto` picks the nearest ancestor local branch (`git merge-base`-based; no reliance on any particular git client's internal branch representation), erroring clearly if none qualifies. Omit entirely for unchanged, pre-existing behavior.
- `--lane <ref>` (repeatable): scores one or more additional refs against the same `--base`, independently of the main report and of each other (parallel change-sets off one trunk, not a dependency chain) — renders as a `### Lanes` section (markdown) or a `"lanes"` array (JSON), each entry carrying its own risk level.
- Findings, one per line, each tagged `[blocker]`/`[warning]`/`[info]`:
  - `oversized-blast-radius` _(warning)_ — blast radius ≥50 symbols, unconditional.
  - `contract:<provider-label>` _(blocker, needs `federation`)_ — this repo's public contract diverged from a linked partner's recorded expectation; a safe no-op with no `[federation] linked_repos` configured.
  - `policy:<rule-id>` _(blocker, needs `policy-lint`)_ — a `.weave/policy.yaml` boundary violation; a safe no-op with no policy file.
  - `phantom:<file>:<message>` _(warning, needs `federation`)_ — an unresolved reference in a changed file, reusing `weave verify`'s own check.
- Output: one markdown/JSON artifact — a `**Blast radius: Low|Medium|High|Critical** (...)` header, a `### Findings` list (markdown) or `"risk"` string + `"findings"` array of `{id, severity, annotation_level, message, waived}` (JSON, `annotation_level` being GitHub Checks API's own `failure`/`warning`/`notice`) — a stable, documented contract for wiring into an external LLM reviewer or a `gh pr comment`/Checks annotation step.
- The markdown lists at most 50 findings (every blocker is always listed, and a final line counts the rest); `--format json` keeps all of them. The cap exists because a Rust codebase can produce hundreds of unresolved-reference warnings, which made one report 342 KB, over GitHub's 65,536-character comment limit.
- Configuration lives in CLI flags / the CI pipeline, never `.weave/config.toml`, by design.

---

## Configuration Reference by Tier and Feature

| Tier                    | Config Section       | Key Settings                                                                                                                                                                  |
| :---------------------- | :------------------- | :---------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| **Always available**    | `mode`               | `mode = "single"` or `"multiple"`                                                                                                                                             |
|                         | `[storage]`          | `home = "/path/to/vault"` (also settable via `WEAVE_HOME`)                                                                                                                    |
| **Standard** (`team`)   | `[federation]`       | `linked_repos = ["../repo-b"]`, `staleness_policy = "strict"` (`warn`/`strict`/`ignore`)                                                                                      |
|                         | `[vector]`           | `allow_mock = false` (default; set `true` only to populate `vec_chunks` with deterministic `mock-fnv-v1` test hashes); `provider = "bge"` (opt-in feature `vector-bge`) selects the real offline BGE provider instead |
|                         | `[watch]`            | `enabled = true`, `debounce_ms = 2000`, `blast_radius_ceiling = 200`                                                                                                          |
|                         | `[report]` / `[viz]` | `format = "all"`, `auto_open = false`, `report_type = "static"`                                                                                                               |
| **Optional add-ons**    | `[slm]`              | `model = "qwen2.5-coder-0.5b"`                                                                                                                                                |
| **Custom**              | `[rbac.users]`       | `<subject> = ["internal"]` bypasses masking; `["allow-drift"]` grants waiver permission; any other role name is an unprivileged label (see §6 in the Configuration Reference) |
|                         | `[rbac]`             | `require_identity = true` — refuses to start `weave serve --mcp` without `--as` (same as `--require-as`)                                                                      |
|                         | `[rbac.scim]`        | `token = "<secret>"` — requires a matching `Authorization: Bearer` header on every `weave rbac serve-scim` request                                                            |
|                         | `[hub]`              | `url = "http://weave-hub:8080"`, `snapshot_retention = 20`, `token = "<secret>"` (only if the registry was started with `--auth-token`)                                       |

`[index]` bailout thresholds are compiled-in defaults, not a config section — see the full Configuration Reference for what's actually read from `.weave/config.toml`.
