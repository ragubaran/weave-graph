#!/usr/bin/env bash
# Multi-repo federation benchmark. Every directory passed becomes its own
# weave repo (its own .weave/), is indexed, and each pair is composed with
# `weave link`. Then it times the federated read paths and contract checks.
#
# Usage: scripts/bench_federation.sh <dir> <dir> [<dir> ...]
# Env:   WEAVE_BIN       weave binary built with the `federation` feature
#                        (default: target/release/weave)
#        RUNS            repetitions for repeatable steps (default: 5)
#        QUERY_SYMBOL    symbol for query-federated (skipped when unset)
#        DRIFT_FILE      path inside the LAST repo to drop a new public
#        DRIFT_BODY      declaration into; both needed for the drift steps
#
# Needs GNU time (/usr/bin/time -f). Source dirs are copied; the originals
# are never touched. Prints markdown tables and the host load, since
# wall-clock on a shared machine is only meaningful next to its load.
set -euo pipefail
cd "$(dirname "$0")/.."

WEAVE=${WEAVE_BIN:-$PWD/target/release/weave}
RUNS=${RUNS:-5}

if [ "$#" -lt 2 ]; then
    echo "usage: $0 <dir> <dir> [<dir> ...]" >&2
    exit 2
fi
if [ ! -x "$WEAVE" ]; then
    echo "missing $WEAVE; build it: cargo build --release -p weave-graph-cli --features team" >&2
    exit 2
fi
if [ ! -x /usr/bin/time ]; then
    echo "needs GNU time at /usr/bin/time" >&2
    exit 2
fi

WORK=$(mktemp -d)
trap 'rm -rf "$WORK"' EXIT

# run_timed <cmd...>: sets T_MS (wall) and T_RSS (peak MiB); stdout/stderr
# go to $WORK/out and $WORK/err; returns the command's exit code.
T_MS=0
T_RSS=0
run_timed() {
    local start end rc=0
    start=$(date +%s%N)
    /usr/bin/time -f '%M' -o "$WORK/rss" "$@" >"$WORK/out" 2>"$WORK/err" || rc=$?
    end=$(date +%s%N)
    T_MS=$(((end - start) / 1000000))
    T_RSS=$(($(tail -n 1 "$WORK/rss") / 1024))
    return "$rc"
}

# repeat <label> <cmd...>: RUNS timed runs; sets M_MS (median wall) and
# M_RSS (max peak) and leaves the last run's output in $WORK/out.
M_MS=0
M_RSS=0
repeat() {
    local times=() rss=0 i rc=0
    for ((i = 0; i < RUNS; i++)); do
        run_timed "$@" || rc=$?
        times+=("$T_MS")
        ((T_RSS > rss)) && rss=$T_RSS
    done
    M_MS=$(printf '%s\n' "${times[@]}" | sort -n | awk '{a[NR]=$1} END{print (NR%2)?a[(NR+1)/2]:int((a[NR/2]+a[NR/2+1])/2)}')
    M_RSS=$rss
    return "$rc"
}

kib() { du -k "$1" 2>/dev/null | cut -f1; }

echo "## Federation benchmark"
echo
echo "- Host: $(uname -sr), $(nproc) vCPU, load average at start: $(cut -d' ' -f1-3 /proc/loadavg)"
echo "- weave: $("$WEAVE" --version 2>&1 | head -n 1)"
echo "- Repeats per repeatable step: $RUNS (median wall-clock; peak RSS is the max)"
echo

# 1. Provision and index each repo.
NAMES=()
echo "### Per-repo cold index"
echo
echo "| Repo | Source files | Index wall (ms) | Peak RSS (MiB) | .weave/graph.db (KiB) | Status |"
echo "| :--- | ---: | ---: | ---: | ---: | :--- |"
for src in "$@"; do
    name=$(basename "$src")
    NAMES+=("$name")
    mkdir -p "$WORK/$name"
    (cd "$src" && tar --exclude=.git --exclude=target --exclude=node_modules -cf - .) |
        tar -xf - -C "$WORK/$name"
    files=$(find "$WORK/$name" -type f | wc -l)
    (cd "$WORK/$name" && "$WEAVE" init --mode multiple >/dev/null 2>&1)
    run_timed "$WEAVE" index --path "$WORK/$name" ||
        { echo "index failed for $name:"; cat "$WORK/err"; exit 1; }
    status=$("$WEAVE" status --path "$WORK/$name" 2>&1 | tr '\n' ' ' | sed 's/  */ /g')
    echo "| $name | $files | $T_MS | $T_RSS | $(kib "$WORK/$name/.weave/graph.db") | ${status:0:90} |"
done
echo

# 2. Link every pair.
echo "### \`weave link\` per pair (re-parses both repos' source every run)"
echo
echo "| Pair | Composite nodes | Repo-local edges | Cross-repo edges | Cycles | Link median (ms) | Peak RSS (MiB) | Federated db (KiB) |"
echo "| :--- | ---: | ---: | ---: | ---: | ---: | ---: | ---: |"
PAIR_TOTAL_MS=0
PAIRS=0
for ((i = 0; i < ${#NAMES[@]}; i++)); do
    for ((j = i + 1; j < ${#NAMES[@]}; j++)); do
        a=${NAMES[$i]}
        b=${NAMES[$j]}
        repeat "$WEAVE" link "$WORK/$a" "$WORK/$b" ||
            { echo "link failed for $a + $b:"; cat "$WORK/err"; exit 1; }
        nodes=$(grep -o '[0-9]* composite nodes' "$WORK/out" | head -n 1 | cut -d' ' -f1)
        local_edges=$(grep -o '[0-9]* repo-local' "$WORK/out" | head -n 1 | cut -d' ' -f1)
        cross=$(grep -o '[0-9]* newly resolved' "$WORK/out" | head -n 1 | cut -d' ' -f1)
        cycles=$(grep -o '^- [0-9]* circular' "$WORK/out" | head -n 1 | cut -d' ' -f2)
        echo "| $a + $b | ${nodes:-?} | ${local_edges:-?} | ${cross:-?} | ${cycles:-?} | $M_MS | $M_RSS | $(kib "$WORK/$a/.weave/federation/$b.db") |"
        PAIR_TOTAL_MS=$((PAIR_TOTAL_MS + M_MS))
        PAIRS=$((PAIRS + 1))
    done
done
echo
echo "All $PAIRS pair(s) linked back to back: $PAIR_TOTAL_MS ms of link time in total."
echo

FIRST=${NAMES[0]}
SECOND=${NAMES[1]}
LAST=${NAMES[$((${#NAMES[@]} - 1))]}
PRIOR=${NAMES[$((${#NAMES[@]} - 2))]}

# 3. Federated reads and contract checks.
echo "### Federated reads and contract checks (pair: $FIRST + $SECOND)"
echo
echo "| Step | Median (ms) | Peak RSS (MiB) | Notes |"
echo "| :--- | ---: | ---: | :--- |"
if [ -n "${QUERY_SYMBOL:-}" ]; then
    for expr in "callers($QUERY_SYMBOL)" "impact($QUERY_SYMBOL)"; do
        repeat "$WEAVE" query-federated "$WORK/$FIRST" "$WORK/$SECOND" "$expr" || true
        echo "| \`query-federated \"$expr\"\` | $M_MS | $M_RSS | $(wc -l <"$WORK/out") output line(s) |"
    done
fi
mkdir -p "$WORK/report"
repeat "$WEAVE" report-federated "$WORK/$FIRST" "$WORK/$SECOND" --out "$WORK/report" || true
echo "| \`report-federated\` | $M_MS | $M_RSS | writes the .canvas |"
repeat "$WEAVE" check-contracts --path "$WORK/$FIRST" || true
echo "| \`check-contracts\` (no drift) | $M_MS | $M_RSS | re-parses each linked provider |"

# 4. Drift: a new public declaration in the last repo, checked from the
# consumer that links to it.
if [ -n "${DRIFT_FILE:-}" ] && [ -n "${DRIFT_BODY:-}" ]; then
    mkdir -p "$(dirname "$WORK/$LAST/$DRIFT_FILE")"
    printf '%s\n' "$DRIFT_BODY" >"$WORK/$LAST/$DRIFT_FILE"
    rc=0
    repeat "$WEAVE" check-contracts --diff --path "$WORK/$PRIOR" || rc=$?
    echo "| \`check-contracts --diff\` (drift in $LAST, consumer $PRIOR) | $M_MS | $M_RSS | exit code $rc |"
    run_timed "$WEAVE" index --incremental --path "$WORK/$LAST" || true
    echo "| \`index --incremental\` of $LAST after one new file | $T_MS | $T_RSS | reindexes only the changed file |"
    run_timed "$WEAVE" link "$WORK/$PRIOR" "$WORK/$LAST" || true
    echo "| \`link\` $PRIOR + $LAST after that edit | $T_MS | $T_RSS | one run; full re-parse and re-compose |"
fi
echo
