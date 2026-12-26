# Local SLM & `weave ask` — Usage Guide

(feature: `slm`, built from source only — in neither prebuilt binary)

Natural-language terminal querying over the code graph: a deterministic,
zero-LLM router by default, with an optional local-model layer that
explains an already-executed, already-masked result in plain English.
Nothing on this page touches indexing, `watch`, or MCP — `slm` is
explicit-invocation-only, at a terminal, by a human.

```bash
cargo build --release -p weave-graph-cli --no-default-features --features slm
# combine with rbac to get --as masking on `weave ask`:
cargo build --release -p weave-graph-cli --no-default-features --features slm,rbac
```

## 1. `weave ask` — deterministic router

```bash
weave ask "who calls push_with_backoff?"
weave ask "what calls push_with_backoff?" --dry-run   # print the routed call, don't execute it
weave ask "who calls push_with_backoff?" --json        # structured output
weave --as alice ask "who calls push_with_backoff?"     # RBAC-masked view (feature: rbac)
```

No model is required for this. A zero-RAM deterministic `FuzzyRouter` maps
the question's symbol-like token onto a graph query (`callers(...)`,
`callees(...)`, `path(...)`, …) and runs it through the same masking layer
as `weave query`/`report`/`export`. If `[slm] model` is configured and its
weights are present, routing instead goes through the local model first and
falls back to the deterministic router on any failure — same masked result
either way.

## 2. `weave slm pull` / `list` / `doctor`

```bash
weave slm pull qwen2.5-coder-0.5b --sha256 <64-char-hex-digest>
weave slm list
weave slm doctor
```

- `pull` downloads a registry model into `$XDG_CACHE_HOME/weave/models/<name>.gguf`
  (falls back to `$HOME/.cache/weave/models/`). `--sha256` is required —
  get the publisher's hosted digest from the model's Hugging Face file page
  (or its API) and verify it against that, never a self-computed hash. A
  checksum mismatch removes the partial download; there is no insecure
  fallback.
- `list` shows every registry model and whether it's downloaded.
- `doctor` runs the held-out routing self-check against the configured
  model — this validates routing accuracy, not generation quality.

Configure the active model in `.weave/config.toml`:

```toml
[slm]
model = "qwen2.5-coder-0.5b"
```

## 3. `weave ask --generate` — plain-English explanation (P5.1)

```bash
weave ask "who calls push_with_backoff?" --generate
```

Runs the deterministic, masked result through the local model to produce a
2-4 sentence explanation. Needs an already-executed query, not
`--dry-run`. Restricted to `<=2B`-parameter models for now
(`qwen2.5-coder-0.5b`, `qwen2.5-coder-1.5b`) — any other configured model
errors clearly rather than running ungated; the 3b/7b registry entries
aren't accuracy-gated for free-form prose yet.

**Binary requirement**: needs `llama-completion` on `PATH` (override with
`WEAVE_LLM_BIN`), the one-shot batch binary from `llama.cpp`'s `tools/completion`
target — **not** `llama-cli`, which on current `llama.cpp` builds is a chat
TUI that never exits non-interactively and will hang forever waiting at an
interactive prompt. Two install paths:

**Quick (prebuilt binary, Linux x86_64/arm64 or macOS Apple Silicon only)**:

```bash
./scripts/install_llama_completion.sh
export WEAVE_LLM_BIN="$HOME/.cache/weave/runtime/llama-completion"
```

Downloads the current `llama.cpp` release's prebuilt archive, verifies it
actually contains `llama-completion` before installing, and skips entirely
if a `llama-completion` is already on `PATH`. **Upstream publishes no
checksum file for these archives** — by default this path is verified by
TLS only, not by content hash. It warns loudly about that before
downloading, warns (and exits non-zero) on an unsupported OS/arch rather
than guessing a URL, and errors clearly if a given release's archive turns
out not to ship the binary rather than installing something else silently.
Set `LLAMA_CPP_SHA256=<digest>` (alongside a pinned `LLAMA_CPP_TAG=<tag>`)
to have it verify the archive against a hash you trust before installing —
same checksum-or-refuse discipline as `weave slm pull --sha256`, just
opt-in here since there's no publisher-hosted digest to default to.

**Verified (build from source, any platform)**:

```bash
cmake -B build -DCMAKE_BUILD_TYPE=Release
cmake --build build --config Release --target llama-completion -j"$(nproc)"
# install the resulting binary (and its .so deps) onto PATH
```

Compiling the public source yourself has no checksum gap to begin with —
prefer this if the quick path's trust tradeoff isn't acceptable.

**Caching**: every generated explanation is cached under
`.weave/ask_cache/`, keyed by `(identity, model, query, result)`. A masked
view is never regenerated twice, and two identities never share a cache
entry for the same question. To force a fresh generation (e.g. after
changing model or decoding settings), clear the cache directory.

**RBAC interaction** (feature: `rbac`): masking happens before routing, not
after. A masked identity's question naming an invisible symbol fails to
route at all — the symbol name never reaches the model prompt, the output,
or an error message.

## 4. Quality notes

Generation runs CPU-only, deterministically (`--temp 0`) with
`--repeat-penalty 1.3` to avoid a greedy-decoding repetition trap found in
testing (both model sizes loop on repeated sentences, or echo the prompt's
own instructions, without a repeat penalty). Expect generation to take up
to several minutes on modest CPU hardware for a 256-token explanation.

Treat `--generate` output as an explanation aid, not a fact source — the
deterministic, masked query result it explains is the ground truth. Review
generated prose before relying on it; it can still occasionally
misdescribe a concrete detail (e.g. calling a real file path
"hypothetical") even when the surrounding explanation is coherent.

## 5. `weave journal`

```bash
weave journal [--since <ref>]
```

Synthesizes a changelog from the combined git diff and graph delta since a
given ref (default: last indexed commit) — bundled under the same `slm`
feature flag, unrelated to `weave ask`.
