# change

Measure impact before editing a symbol, then measure the real impact — and find
candidate tests to run — once the edit is committed.

**Use this when**: you've already located the change site (see [explore](explore.md)) and
are about to edit, or just finished editing.

**Use a sibling instead**: still locating the change site — use [explore](explore.md).
Producing a risk-scored artifact for a reviewer — use [review](review.md).

## Steps

1. **Before editing** — baseline the current impact against your target branch:
   ```
   weave blast --base <target-branch> [--direction callers|callees|both] [--depth N|all]
   ```
   Always available (`weave blast` has no feature gate; no GitHub networking). Default
   direction is `callers` (who's affected), default depth is 2 hops. This is your "before"
   picture: what the target branch already diverges on, prior to your own change.

2. **Make the edit.**

3. **Commit it.** `weave blast` diffs two git refs (`--base` against `HEAD`), not the dirty
   working tree — a WIP commit is enough to make the edit visible to the next step.

4. **After committing** — re-run the same command:
   ```
   weave blast --base <target-branch> --format json
   ```
   The diff now includes your change. The JSON output's `candidate_tests` field names
   tests worth running before you push; `exported_touched`/`untested_touched` flag any
   directly-edited exported symbol, and whether it has a real test caller in the graph
   (not just a naming-convention guess).

5. **Scope a pre-flight check to the file you just touched:**
   ```
   weave verify --file <path> [--range <start:end>]
   ```
   Requires the `federation` feature (Standard `weave` and Custom `weave-custom` both ship
   it). Branch on its exit code:
   - **0 (pass)**: clean, proceed to [review](review.md) or push.
   - **1 (fail)**: a real problem the finding list names (phantom symbols, submodule
     encapsulation violations) — fix it before proceeding.
   - **2 (incomplete)**: the check couldn't fully judge this file (e.g. it isn't indexed
     yet) — run `weave index` and re-run before treating this as safe.
