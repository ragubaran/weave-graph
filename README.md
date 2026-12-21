# weave-graph

**Give Claude Code, Cursor, and Codex instant call-graph and blast-radius awareness — 100% offline, <80 MB RAM, a single Rust binary (13.68 MiB with 8 languages, 44.55 MiB with every grammar, as published in `v1.0.2`; `v1.0.1` shipped at 13.45 MiB / 44.51 MiB).**

[![Release v1.0.2](https://img.shields.io/github/v/release/ragubaran/weave-graph)](https://github.com/ragubaran/weave-graph/releases/tag/v1.0.2)
[![CI Pipeline](https://github.com/ragubaran/weave-graph/actions/workflows/ci.yml/badge.svg?branch=main)](https://github.com/ragubaran/weave-graph/actions/workflows/ci.yml)
[![License: MIT](https://img.shields.io/badge/license-MIT-blue.svg)](LICENSE)

Stop burning agent context windows on multi-turn `grep` loops and broken refactors. `weave` parses your codebase with Tree-sitter into an embedded SQLite + 32-bit CSR graph, then answers **exact callers, callees, impact radius, and PR blast radius** locally in milliseconds over CLI or MCP.

---

## Verified Benchmarks (`v1.0.2`, Linux x86_64)

Measured on release binaries (`6 vCPUs`, `11 GiB RAM`) — full breakdown in [docs/performancev1.md](docs/performancev1.md). Corpus benchmarks below predate `v1.0.2` and are unchanged by it (no code change touched the indexing path); binary sizes and the 500k-symbol/MCP gate are re-measured against the real `v1.0.2` build:

| Corpus | Tier | Indexed Scope | Index Time | Peak RSS | `.weave/graph.db` |
| :--- | :--- | :--- | ---: | ---: | ---: |
| **500k-symbol gate** | `weave-core` | `500,000` symbols | `14.21 s` | **`60 MiB`** (`<= 80 MiB`, `v1.0.1`: `57 MiB`) | — |
| **`kubernetes/kubernetes`** (`383 MiB`) | `weave-core` | `18,369` files / `211,159` symbols / `1.75M` edges | `1m16.40s` | `209.4 MiB` | `303.5 MiB` |
| **`torvalds/linux`** (`1.9 GiB`) | `weave-core` | `65,922` files / `1.36M` symbols / `4.42M` edges | `5m01.33s` | `307.8 MiB` | `972.7 MiB` |
| **`torvalds/linux`** (`1.9 GiB`) | `weave-custom` | `65,931` files / `1.36M` symbols / `4.42M` edges | `8m46.20s` | `1,261.4 MiB` | `1.31 GiB` |

- **Binary size**: `12.98 MiB` (`weave-core`, `--no-default-features`; `v1.0.1`: `12.84 MiB`). As published, `weave` is **`44.55 MiB`** and `weave-custom` **`45.02 MiB`** (both include `lang-extended`; `v1.0.1`: `44.51` / `44.95 MiB`); built with `--no-default-features` they are `13.68 MiB` and `14.14 MiB` (`v1.0.1` release: `13.45` / `13.89 MiB`).
- **Callers query accuracy & speed**: `100.0%` recall (`8/8` TP) across Rust, TypeScript, and Python at **`7.46–9.06 ms`** per CLI query and **`1.64–2.83 ms/call`** over batched MCP (unchanged from `v1.0.1`; no retrieval-path code changed).
- **MCP long-session benchmark**: `weave_impact_radius` default direction changed from `callees` to `callers` in Phase 18 (P18.11) to match `weave blast`'s semantics; `callers` is an unbounded-depth BFS (PERF-G21), so the same 200-query session now measures `24 MiB` peak RSS / `~25 ms` avg query (was `13 MiB` / `~3 ms` under the old `callees` default) — a known, deliberate tradeoff from the direction change, not a regression. Calling with `"direction":"callees"` reproduces the original `~3 ms`/`13 MiB` numbers exactly.

---

## 3-Step Quickstart

### 1. Install `weave` (`v1.0.2`)

Download a prebuilt archive from **[GitHub Releases](https://github.com/ragubaran/weave-graph/releases/tag/v1.0.2)** (Linux GNU/MUSL `x86_64`/`aarch64`, macOS Apple Silicon/Intel, Windows `x86_64`), or install directly:

```bash
# macOS (Apple Silicon)
curl -fsSL https://github.com/ragubaran/weave-graph/releases/download/v1.0.2/weave-v1.0.2-aarch64-apple-darwin.tar.gz | tar -xz -C ~/.local/bin weave

# Linux (x86_64)
curl -fsSL https://github.com/ragubaran/weave-graph/releases/download/v1.0.2/weave-v1.0.2-x86_64-unknown-linux-gnu.tar.gz | tar -xz -C ~/.local/bin weave

# Or build from Git with Cargo
cargo install --git https://github.com/ragubaran/weave-graph.git weave-graph-cli --features team
```

### 2. Initialize and Index Your Repo

```bash
cd your-repo
weave init --mode single    # creates .weave/config.toml and .mcp.json
weave index                 # builds .weave/graph.db atomically
weave query "callers(AuthService.verify)"
weave blast --base main     # deterministic PR blast-radius report
```

### 3. Connect Your AI Coding Agent (`.mcp.json`)

`weave init` writes `.mcp.json` automatically, or paste this into Claude Code, Cursor, or Codex:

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

`weave serve --mcp` binds strictly to localhost, reloads automatically after external reindexes, and exposes deterministic structural tools:
- `weave_repo_map` — ranked architectural overview within a token budget
- `weave_file_api` — signatures and spans without reading entire files
- `weave_trace_calls` — exact incoming/outgoing call chains (`precise: true` filters heuristic edges)
- `weave_impact_radius` — transitive blast radius before editing a symbol: everything that depends on it (`direction: "callees"` for what it depends on)
- `weave_working_tree_impact` — after editing: touched symbols, what depends on them, and candidate tests, for your uncommitted changes
- `weave_explore` — one-call budgeted context bundle (summary + callers + impact + source excerpt)
- `weave_find_all` — exhaustive symbol-aware search (`team`/`custom`)
- `weave_check_freshness` & `weave_verify` — git/working-tree freshness and unresolved-reference verification

---

## Two Release Tiers: `weave` vs. `weave-custom`

| Tier | Release Binary | Size (Linux x86_64, as published) | Best For |
| :--- | :--- | ---: | :--- |
| **Standard (`team`)** | `weave` | `44.55 MiB` (`v1.0.1`: `44.51 MiB`) | Individual developers & teams: AST indexing, CSR graph, `docs` wikilinks, `federation` multi-repo contracts, BM25 (`fts`), `vector`, `weave blast`, local MCP |
| **Custom (`custom`)** | `weave-custom` | `45.02 MiB` (`v1.0.1`: `44.95 MiB`) | Air-gapped & regulated teams: everything in `team` + query-layer **RBAC** (`--as` + SCIM 2.0), **`policy-lint`** architectural rules, **`pr-review`** deterministic risk scoring, **`hub`** snapshot sync with cryptographic provenance, and **`otel`** trace overlays |

Both tiers support `weave init --mode single` (monorepo / single service) and `weave init --mode multiple` (federated local repos).

---

## Documentation

- **End-User Guides**: [Getting Started](docs/product/getting-started.md) · [CLI Reference](docs/product/cli-reference.md) · [MCP Integration](docs/product/mcp-integration.md) · [Features](docs/product/features.md) · [Configuration](docs/product/configuration.md)
- **Engineering & Internals**: [Architecture & Crate Layout](docs/ARCHITECTURE.md) · [Performance & Profiling v1](docs/performancev1.md) · [Contributing & Invariants](AGENTS.md)

---

## Enterprise & Java Monorepo Support

Using `weave-graph` in a large Java, TypeScript, or polyglot enterprise monorepo?
Need air-gapped deployment (`weave-custom`), custom Tree-sitter/policy rules, or CI PR blast-radius integration? Open a discussion in [GitHub Discussions](https://github.com/ragubaran/weave-graph/discussions) or an issue on [GitHub Issues](https://github.com/ragubaran/weave-graph/issues).

## License

MIT — see [LICENSE](LICENSE).
