# explore

Locate symbols and call sites in the indexed graph before writing or changing any code.

**Use this when**: you need to find where something is defined, what calls it, or what it
depends on, and haven't decided what to edit yet.

**Use a sibling instead**: already know the file/symbol to change — use [change](change.md).
Producing a report for someone else to read — use [review](review.md). Running a final
pre-push gate — use [verify](verify.md).

## Steps

1. Find candidates by keyword:
   ```
   weave search "<keyword>" [--limit N] [--semantic]
   ```
   Requires the `fts` feature (Standard `weave` and Custom `weave-custom` both ship it).

2. For a specific symbol, inspect its neighbors:
   ```
   weave query "callers(<symbol>)"
   weave query "callees(<symbol>)"
   weave query "path(<a>,<b>)"
   ```
   Always available (`weave query` has no feature gate). Filters compose, e.g.
   `weave query "callers(<symbol>) kind:function lang:rust visibility:public"`.

3. For a full N-hop neighborhood as structured data:
   ```
   weave export --symbol <symbol> --depth <n>
   ```

4. Before relying on any of the above, run a pre-flight sanity check:
   ```
   weave verify
   ```
   Requires the `federation` feature (Standard `weave` and Custom `weave-custom` both ship
   it). Branch on its exit code:
   - **0 (pass)**: the graph is sound — trust the search/query/export results above.
   - **1 (fail)**: read the printed findings (phantom symbols, stale submodule references).
     A query result built on top of these may be wrong — fix the finding or scope around it
     before trusting what you found.
   - **2 (incomplete)**: some check couldn't run (e.g. the file you care about isn't
     indexed yet — run `weave index`). Proceed, but say in your own findings that this
     check was skipped rather than treating it as a pass.
