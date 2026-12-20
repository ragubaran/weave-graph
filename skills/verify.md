# verify

Final deterministic pre-flight gate: phantom symbols, submodule encapsulation violations,
and stale submodule references — independent of whether you used
[change](change.md)/[review](review.md) first.

**Use this when**: right before a push, or as a CI step, regardless of what else ran.

**Use a sibling instead**: still locating code — use [explore](explore.md). Want a
narrative report for a human reviewer — use [review](review.md).

**Edition**: requires the `federation` feature — shipped in both the Standard (`weave`)
and Custom (`weave-custom`) tiers.

## Steps

1. Run it, whole-repo or scoped:
   ```
   weave verify [--file <path> [--range <start:end>]] [--submodules] [--format text|json]
   ```
   `--range` requires `--file`. `--submodules` narrows to only the submodule-relevant
   checks (encapsulation + stale references).

2. **The exit code is the point** — branch on it, don't just read the text output:
   - **0 (pass)**: nothing found. Proceed (push, merge, continue the loop).
   - **1 (fail)**: real findings are printed (phantom symbols, submodule boundary
     violations, stale submodule references). Fix them and re-run before proceeding —
     never treat a fail as a warning to note and move past.
   - **2 (incomplete)**: the check couldn't fully judge something (commonly: the file or
     range you scoped to isn't indexed). Run `weave index` and re-run. Don't treat
     incomplete as equivalent to pass.

3. To automate this as a local git gate instead of running it by hand:
   ```
   weave hooks install [--force]
   ```
   Writes a `pre-push` hook that runs `weave blast` / `weave check-contracts --submodules`
   before every push, offline (no GitHub networking). `weave hooks uninstall` removes it
   (only if `weave hooks install` wrote it).

4. If this repo is linked to a partner repo (`weave link`), also gate on cross-repo
   contract drift:
   ```
   weave check-contracts [--diff] [--scoped] [--warn-only]
   ```
   Requires `federation`, same as `weave verify` and `weave link`. `--scoped` fails CI
   only on symbols this repo actually imports from the provider; everything else is
   reported, never blocking.
