# weave-graph Documentation

User-facing documentation for `weave` (`v1.0.2`; prior release `v1.0.1` remains published).

- **[Getting Started](getting-started.md)** — install `v1.0.2`, initialize a repository, configure multi-repo federation, and run queries.
- **[Verify `v1.0.2` Release Archives](install-1.0.2-testing.md)** — download, verify `SHA256SUMS.txt` checksums, confirm build provenance + Sigstore signature, and smoke-test prebuilt `v1.0.2` release binaries across macOS, Linux, and Windows (`v1.0.1` steps: [install-1.0.1-testing.md](install-1.0.1-testing.md)).
- **[CLI Reference](cli-reference.md)** — every command and flag across Standard (`weave`), Self-Hosted (`weave-custom`), and optional feature builds.
- **[Configuration Reference](configuration.md)** — `.weave/config.toml` and `.weave/contracts.yml` settings across all tiers.
- **[Features](features.md)** — the two release tiers (Standard = `team`, Custom = `custom`, both shipping `viz`/`watch`; Custom also ships `framework-routes`) and the optional add-ons that layer onto either from source (`hygiene`, `notes`, `slm`, `http-compression`, `framework-routes` on Standard), plus the separate `python` wheel.
- **[Self-Hosted & Custom Tier](self-hosted.md)** — enterprise deployment (`weave-custom`), query-layer RBAC, SCIM 2.0 provisioning, architectural policy linting, risk-scored PR review, telemetry overlays, and snapshot sync.
- **[Local SLM & `weave ask`](slm-feature.md)** — deterministic natural-language query routing, local-model prose explanations (`--generate`), model management, and `weave journal` (feature: `slm`).
- **[MCP Integration](mcp-integration.md)** — connecting `weave serve --mcp` to Claude Code, Cursor, Codex, or any MCP client.
- **[CI/CD Pipelines](pipeline.md)** — GitHub Actions workflows, cache hydration, blast-radius gates, and `weave pr-review`.
- **[Release Notes](release-notes.md)** — `v1.0.2`, `v1.0.1`, and `v1.0.0` release history, benchmarks, and engineering gates.

## What is weave-graph?

`weave` builds a queryable code graph for a repository — symbols, call edges, and structural references — using deterministic static analysis (Tree-sitter parsing, embedded SQLite + 32-bit CSR adjacency, zero LLM, zero cloud egress) and serves it to both developers (CLI queries, Markdown/Canvas reports, PR blast radius) and AI coding agents (a localhost-only Model Context Protocol server).

## Installation (`v1.0.2`)

Prebuilt binaries for **`weave`** (Standard / `team`) and **`weave-custom`** (Self-Hosted / `custom`) are published on **[GitHub Releases (`v1.0.2`)](https://github.com/ragubaran/weave-graph/releases/tag/v1.0.2)** with `SHA256SUMS.txt` verification, signed build provenance, and a Sigstore signature per archive:

### 1. Prebuilt Release Binaries (macOS, Linux, Windows)

```bash
# macOS (Apple Silicon)
curl -fsSL https://github.com/ragubaran/weave-graph/releases/download/v1.0.2/weave-v1.0.2-aarch64-apple-darwin.tar.gz | tar -xz -C ~/.local/bin weave

# Linux (x86_64 GNU)
curl -fsSL https://github.com/ragubaran/weave-graph/releases/download/v1.0.2/weave-v1.0.2-x86_64-unknown-linux-gnu.tar.gz | tar -xz -C ~/.local/bin weave

# Linux (x86_64 static MUSL)
curl -fsSL https://github.com/ragubaran/weave-graph/releases/download/v1.0.2/weave-v1.0.2-x86_64-unknown-linux-musl.tar.gz | tar -xz -C ~/.local/bin weave
```

*(For Intel macOS `x86_64-apple-darwin`, Linux ARM64 `aarch64-unknown-linux-musl`, Windows `x86_64-pc-windows-msvc.zip`, or `weave-custom` archives, see [Verify `v1.0.2` Release Archives](install-1.0.2-testing.md).)*

### 2. Cargo (from Git)

```bash
# Standard tier (`docs`, `federation`, `fts`, `vector`)
cargo install --git https://github.com/ragubaran/weave-graph.git weave-graph-cli --features team

# Self-Hosted / Custom tier (`team` + `rbac`, `policy-lint`, `pr-review`, `hub`, `provenance`, `otel`)
cargo install --git https://github.com/ragubaran/weave-graph.git weave-graph-cli --features custom
```

### 3. Build from Source

```bash
git clone https://github.com/ragubaran/weave-graph.git
cd weave-graph
cargo build --release -p weave-graph-cli --features team
cp target/release/weave ~/.local/bin/
```

*(For Python bindings, build a wheel locally from `crates/weave-graph-python` with `maturin build --release --features python,extension-module`.)*

See the repository root [`README.md`](../../README.md) and [`docs/ARCHITECTURE.md`](../ARCHITECTURE.md) for crate architecture and benchmark summaries.
