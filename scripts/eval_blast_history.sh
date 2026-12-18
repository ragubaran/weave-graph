#!/usr/bin/env bash
# Hunk-level vs file-level `weave blast` sizes, compared across
# real commits from this repo's own git history (never synthetic diffs).
#
# For each commit: index it at that exact commit (enabling hunk
# precision), run `weave blast --base <parent>`, then corrupt
# `.weave/last_indexed_sha` and run it again (forcing the pre-Phase-18
# file-level fallback) — same repo, same diff, only the precision mode
# differs. Asserts hunk's touched/impacted sets are never larger than
# file's, and reports the size reduction.
#
# Usage: scripts/eval_blast_history.sh [repo-dir] [commit-count]
# repo-dir must be a full git clone with history (not a shallow or
# history-less checkout) — the mutagen-synced dev copy on this session's
# VM has no .git at all, so a separate `git clone` is needed there.
# Env:   WEAVE_BIN (default: target/release/weave)
set -euo pipefail
cd "$(dirname "$0")/.."

REPO=${1:-.}
COUNT=${2:-15}
WEAVE=${WEAVE_BIN:-$PWD/target/release/weave}

if [ ! -x "$WEAVE" ]; then
    echo "missing $WEAVE; build it: cargo build --release -p weave-graph-cli --features team" >&2
    exit 2
fi
if ! git -C "$REPO" rev-parse --is-inside-work-tree >/dev/null 2>&1; then
    echo "$REPO is not a git repository with history" >&2
    exit 2
fi

WORK=$(mktemp -d)
trap 'git -C "$REPO" worktree remove --force "$WORK/wt" >/dev/null 2>&1 || true; rm -rf "$WORK"' EXIT

field() {
    python3 -c "import json,sys; print(json.load(sys.stdin)['$1'])"
}

echo "## Blast-radius precision over real history"
echo
echo "- Repo: \`$REPO\`, last $COUNT non-merge commits touching \`crates/\`"
echo
echo "| Commit | Hunk impacted | Hunk precision | File impacted | File precision | Shrink |"
echo "| :--- | ---: | :---: | ---: | :---: | ---: |"

total_hunk=0
total_file=0
rows=0
violations=0
reached_hunk=0
for sha in $(git -C "$REPO" log --no-merges --format=%H -n "$COUNT" -- crates); do
    parent=$(git -C "$REPO" rev-parse "${sha}^" 2>/dev/null) || continue

    rm -rf "$WORK/wt"
    git -C "$REPO" worktree add -q --detach "$WORK/wt" "$sha"
    (cd "$WORK/wt" && "$WEAVE" init --mode single >/dev/null 2>&1 && "$WEAVE" index >/dev/null 2>&1)

    hunk_json=$("$WEAVE" blast --path "$WORK/wt" --base "$parent" --format json 2>/dev/null || true)
    hunk_count=$(echo "$hunk_json" | field impacted_count 2>/dev/null || echo "")
    hunk_prec=$(echo "$hunk_json" | field precision 2>/dev/null || echo "")

    echo corrupted-sha >"$WORK/wt/.weave/last_indexed_sha"
    file_json=$("$WEAVE" blast --path "$WORK/wt" --base "$parent" --format json 2>/dev/null || true)
    file_count=$(echo "$file_json" | field impacted_count 2>/dev/null || echo "")
    file_prec=$(echo "$file_json" | field precision 2>/dev/null || echo "")

    git -C "$REPO" worktree remove --force "$WORK/wt"

    if [ -z "$hunk_count" ] || [ -z "$file_count" ]; then
        echo "| \`${sha:0:9}\` | — | — | — | — | skipped (no parseable blast output) |"
        continue
    fi

    short=${sha:0:9}
    # The only real invariant: hunk mode never finds MORE than file mode
    # does. A commit where hunk precision wasn't reached (binary/deleted
    # files, no usable diff) legitimately shows "file" on both runs —
    # that is a fallback, not a violation of the size invariant.
    if [ "$hunk_count" -le "$file_count" ]; then
        status=ok
    else
        status="VIOLATION"
        violations=$((violations + 1))
    fi
    shrink="n/a"
    if [ "$file_count" -gt 0 ]; then
        shrink=$(python3 -c "print(f'{100 * (1 - $hunk_count / $file_count):.0f}%')")
    fi
    echo "| \`$short\` | $hunk_count | $hunk_prec | $file_count | $file_prec | $shrink ($status) |"
    total_hunk=$((total_hunk + hunk_count))
    total_file=$((total_file + file_count))
    rows=$((rows + 1))
    if [ "$hunk_prec" = "hunk" ]; then
        reached_hunk=$((reached_hunk + 1))
    fi
done

echo
if [ "$total_file" -gt 0 ]; then
    overall=$(python3 -c "print(f'{100 * (1 - $total_hunk / $total_file):.0f}%')")
else
    overall="n/a"
fi
echo "Overall: $total_hunk hunk-precision vs $total_file file-level impacted symbols across $rows commit(s) ($overall smaller)."
echo "Hunk <= file held on every commit: $((rows - violations))/$rows."
echo "Commits that actually reached hunk precision (vs. falling back to file-level): $reached_hunk/$rows."
echo
echo "Limitation: commits where blast itself errored (e.g. no source files changed in"
echo "\`crates/\`, or git reported no parent) are skipped and not counted toward the totals."
if [ "$violations" -gt 0 ]; then
    echo "::error:: hunk precision exceeded file-level on $violations commit(s)" >&2
    exit 1
fi
