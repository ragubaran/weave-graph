# Getting Started

## Install (`v1.0.2`)

Prebuilt `v1.0.2` binaries (`weave` and `weave-custom`) are published on **[GitHub Releases](https://github.com/ragubaran/weave-graph/releases/tag/v1.0.2)** for Linux (`x86_64` GNU/MUSL, `aarch64` MUSL), macOS (Apple Silicon & Intel), and Windows (`x86_64` MSVC), with signed build provenance and a Sigstore signature per archive. For full checksum verification instructions, see [Verify `v1.0.2` Release Archives](install-1.0.2-testing.md) (`v1.0.1` steps: [install-1.0.1-testing.md](install-1.0.1-testing.md)).

### 1. Prebuilt GitHub Release Archive

```bash
# macOS (Apple Silicon)
curl -fsSL https://github.com/ragubaran/weave-graph/releases/download/v1.0.2/weave-v1.0.2-aarch64-apple-darwin.tar.gz | tar -xz -C ~/.local/bin weave

# Linux (x86_64 GNU)
curl -fsSL https://github.com/ragubaran/weave-graph/releases/download/v1.0.2/weave-v1.0.2-x86_64-unknown-linux-gnu.tar.gz | tar -xz -C ~/.local/bin weave
```

### 2. Cargo (from Git)

```bash
# Standard team build (Single + Multi-repo federation, Markdown docs, FTS5, and vector plumbing)
cargo install --git https://github.com/ragubaran/weave-graph.git weave-graph-cli --features team

# Self-Hosted / Custom build (adds RBAC, Policy Linting, PR Review, Hub Sync, Provenance, and OTel)
cargo install --git https://github.com/ragubaran/weave-graph.git weave-graph-cli --features custom
```

### 3. Build from Source

Requires a Rust 2024-edition toolchain (`rustc 1.93+`):

```bash
git clone https://github.com/ragubaran/weave-graph.git
cd weave-graph
cargo build --release -p weave-graph-cli --features team
cp target/release/weave ~/.local/bin/
```

- `--features team` (`docs` + `federation` + `fts` + `vector`, **`44.51 MiB`** on Linux x86_64, or `13.45 MiB` with `--no-default-features`) is the Standard `weave` release tier.
- `--no-default-features` builds the 8-core-language minimal profile, which drops `lang-extended` (**`12.84 MiB`** on Linux x86_64, `9.67 MiB` on macOS). It is a size profile, not a release tier.
- `--features custom` (**`44.95 MiB`** on Linux x86_64, or `13.89 MiB` with `--no-default-features`) builds the `weave-custom` release tier. See [Self-Hosted](self-hosted.md) and [Features](features.md).

---

## 1. Single Repository Mode — Local Developer Workflow

No optional features required. Operates 100% locally with zero cloud egress.

```bash
cd my-repo
weave init --mode single       # writes .weave/config.toml, auto-registers .mcp.json, updates .gitignore/.ignore
weave index                    # indexes configured languages into .weave/graph.db
weave query "callers(AuthService.verify)"
weave report                   # writes WEAVE_REPORT.md + interactive .canvas file
weave serve --mcp              # starts local MCP server for AI coding agents
```

`.weave/` is where `weave` keeps its index — `weave init` configures `.weave/*` and `!.weave/config.toml` in `.gitignore` and/or `.ignore` so that `.weave/config.toml` can be tracked in version control while derived cache databases are ignored. In addition, `weave init` automatically provisions `.mcp.json` with the `weave` MCP server configuration, enabling seamless zero-config setup for AI coding assistants (Claude Code, Cursor, Windsurf, Antigravity, Gemini, etc.) while non-destructively preserving existing servers like `filesystem`.

### Querying the Graph

`weave query` provides deterministic traversal expressions:

```bash
weave query "callers(AuthService.verify)"     # Inbound calls (who calls this symbol)
weave query "callees(AuthService.verify)"     # Outbound calls (what this symbol calls)
weave query "impact(AuthService.verify)"      # Transitive blast radius across all hops
weave query "path(main, AuthService.verify)"  # Shortest call chain between two symbols
```

### Keeping the Index Current

```bash
weave index --incremental     # Reindexes only changed files
weave status                  # Summary: files, symbols, edges, and pending markers
```

Every `weave index` run takes an advisory file lock (`.weave/index.lock`). If two processes run concurrently (e.g. pre-commit hook and an IDE agent), the second process safely **blocks and waits its turn**. Reads (`weave query`, `weave serve --mcp`) run concurrently without blocking via SQLite WAL mode.

Optionally, run `weave hooks install` once to gate your own `git push` on `weave blast`/`weave check-contracts` locally, offline, before CI ever sees the push:

```bash
weave hooks install     # writes a pre-push hook, no CI wait
weave hooks uninstall    # removes it
```

---

## 2. Multiple Repository Mode — Federation Across Local Repos

Requires `--features team` (or `federation`). Composes separate repository graphs **locally without a centralized server or network traffic**.

### Initializing Multi-Repo Workspaces

In each repository of your ecosystem:

```bash
cd services/auth-service
weave init --mode multiple
weave index

cd ../../services/payment-service
weave init --mode multiple
weave index
```

`--mode multiple` configures the `[federation]` section in `.weave/config.toml`:

```toml
# services/payment-service/.weave/config.toml
mode = "multiple"

[federation]
linked_repos = ["../auth-service"]
staleness_policy = "strict"   # warn | strict | ignore
```

### Linking Repositories

Link repositories to compose their graphs and establish cryptographic contract baselines:

```bash
weave link services/payment-service services/auth-service
```

- Discovers cross-repo call edges and API dependencies.
- Runs Tarjan's Strongly Connected Components (SCC) to detect multi-repo circular dependencies.
- Computes SHA-256 contract hashes of each repository's exported public API and records them as mutual expectations.

### Cross-Repository Queries

Query across the combined multi-repo boundary:

```bash
weave query-federated services/payment-service services/auth-service "callers(AuthService.verify)"
```

Traces call paths starting in `auth-service` that are triggered by handlers in `payment-service`.

### Unified Multi-Repo Architecture Canvas

Render an Obsidian JSON Canvas covering all linked repositories:

```bash
weave report-federated services/payment-service services/auth-service --out FEDERATED_MAP.canvas
```

### Automated CI Contract Gates

Enforce contract compatibility in CI pull requests before merging breaking changes:

```bash
cd services/payment-service
weave check-contracts --diff --scoped
```

- `--diff`: Displays symbol-level added, changed, and removed API declarations.
- `--scoped`: Validates only the exact subset of symbols imported by the consuming repository, avoiding false alarms on unrelated changes.
- Exits non-zero on violations when `staleness_policy = "strict"`.

### Cross-Repo Deprecation Migration Planning

Before deprecating an API in a shared library or service, generate an impact and migration plan:

```bash
cd services/auth-service
weave plan-migration --symbol "TokenValidator.verify_v1"
```

Outputs every file, line number, and consuming symbol across all linked repositories that must be updated.

---

## 3. Self-Hosted & Enterprise Custom Tier

For centralized team infrastructure, private cloud VPCs, or compliance environments, Weave Graph provides the **`weave-custom` build tier** (`--features custom`) — a separate compiled artifact, not a `weave init --mode` value.

- **Role-Based Access Control (RBAC)**: Query-layer security masking across CLI, reports, and MCP tools. Identity comes from `.weave/config.toml`'s `[rbac.users]`, loopback SCIM provisioning, or (with the optional `github-auth` feature) a GitHub token in `WEAVE_GITHUB_TOKEN`.
- **Architectural Policy Linting**: Declare architectural layers in `.weave/policy.yaml` and gate CI pull requests with `weave policy lint`.
- **Distributed Traces & Telemetry**: Import OTLP JSON traces (`weave traces import`) to overlay p50/p95/p99 latencies directly on graph symbols.
- **Schema Registry & Snapshot Hub**: Centralized snapshot synchronization with the standalone `weave-registry` daemon — atomic file-swap hydration (`weave sync pull`) instead of a cold re-parse.

👉 **Read the comprehensive [Self-Hosted & Enterprise Deployment Guide](self-hosted.md) for full configuration, setup instructions, and architecture patterns.**

---

## Next Steps

- **[CLI Reference](cli-reference.md)** — Complete command reference grouped by Profile/Tier.
- **[Configuration Reference](configuration.md)** — `.weave/config.toml` options and environment variables.
- **[Features](features.md)** — In-depth breakdown of optional Cargo features.
- **[Self-Hosted Guide](self-hosted.md)** — Deployment, query-layer RBAC, generic SCIM provisioning, and policy linting.
- **[MCP Integration](mcp-integration.md)** — Setting up Claude Code, Cursor, or Windsurf with `weave serve --mcp`.
