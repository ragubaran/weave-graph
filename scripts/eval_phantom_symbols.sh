#!/usr/bin/env bash
# Phantom-symbol check evaluation.
#
# False-positive rate: `weave verify` run over every file of a real,
# unmodified corpus (default: this repo's own weave-graph-cli/src). On
# compiling code every "unresolved reference" finding is, by definition,
# a false positive for "this symbol doesn't exist" (the code compiles),
# so this is a direct count/rate, not an estimate.
#
# Recall: six real, already-existing call sites in blast.rs are mutated
# one at a time (identifier -> nonexistent / near-miss / wrong-module-path),
# `weave verify --file` is run, the mutation is reverted, and whether the
# mutated name was flagged is recorded per class.
#
# Usage: scripts/eval_phantom_symbols.sh [corpus-dir]
# Env:   WEAVE_BIN (default: target/release/weave, needs the `federation` feature)
set -euo pipefail
cd "$(dirname "$0")/.."

WEAVE=${WEAVE_BIN:-$PWD/target/release/weave}
CORPUS=${1:-crates/weave-graph-cli/src}

if [ ! -x "$WEAVE" ]; then
    echo "missing $WEAVE; build it: cargo build --release -p weave-graph-cli --features federation" >&2
    exit 2
fi

WORK=$(mktemp -d)
trap 'rm -rf "$WORK"' EXIT
cp -a "$CORPUS" "$WORK/src"
(cd "$WORK" && "$WEAVE" init --mode single >/dev/null 2>&1 && "$WEAVE" index >/dev/null 2>&1)

count_phantom() {
    ("$WEAVE" verify --path "$WORK" --format json 2>/dev/null || true) |
        python3 -c "import json,sys; d=json.load(sys.stdin); print(sum(1 for f in d['findings'] if f['check']=='phantom_symbols'))"
}

echo "## Phantom-symbol check evaluation"
echo
echo "- Corpus: \`$CORPUS\`"
echo

baseline=$(count_phantom)
total_symbols=$("$WEAVE" status --path "$WORK" 2>/dev/null | grep "Total Symbols:" | grep -oE '[0-9]+')
echo "### False positives on unmodified code"
echo
echo "| Metric | Value |"
echo "| :--- | ---: |"
echo "| Indexed symbols | $total_symbols |"
echo "| \`phantom_symbols\` findings on clean code (all false positives — the code compiles) | $baseline |"
echo

# file, exact old text (unique in the file), exact new text, mutation class.
# Fields are separated by the ASCII Unit Separator (0x1f), never plain `|`:
# the mutated Rust text itself contains `||`, which would collide with `|`.
US=$'\x1f'
MUTATIONS=(
    "blast.rs${US}let max_hops = parse_depth(depth);${US}let max_hops = parse_depth_totally_made_up_zzz(depth);${US}nonexistent"
    "blast.rs${US}capped_list(&report.changed_files)${US}capped_list_zzz_missing(&report.changed_files)${US}nonexistent"
    "blast.rs${US}let candidate_tests = collect_candidate_tests(&nodes, &impacted_ids);${US}let candidate_tests = collect_candidate_test(&nodes, &impacted_ids);${US}near_miss"
    "blast.rs${US}capped_list(members)${US}caped_list(members)${US}near_miss"
    "blast.rs${US}Some(ranges) => touched.extend(touched_by_ranges(&file_nodes, ranges)),${US}Some(ranges) => touched.extend(wrong::module::touched_by_ranges(&file_nodes, ranges)),${US}wrong_module_path"
    "blast.rs${US}short.starts_with(\"test_\") || is_test_path(&n.path)${US}short.starts_with(\"test_\") || wrong::module::is_test_path(&n.path)${US}wrong_module_path"
)

echo "### Recall on mutated call sites"
echo
echo "| File | Class | Mutated identifier | Flagged? |"
echo "| :--- | :--- | :--- | :---: |"
declare -A class_total class_hit
for entry in "${MUTATIONS[@]}"; do
    IFS="$US" read -r file old new class <<<"$entry"
    target="$WORK/src/$file"
    python3 - "$target" "$old" "$new" <<'PY'
import sys
path, old, new = sys.argv[1], sys.argv[2], sys.argv[3]
text = open(path).read()
assert text.count(old) == 1, f"expected exactly one match of {old!r} in {path}"
open(path, "w").write(text.replace(old, new, 1))
PY
    (cd "$WORK" && "$WEAVE" index >/dev/null 2>&1)
    mutated_name=$(echo "$new" | grep -oE '[a-zA-Z_][a-zA-Z0-9_]*\(' | tail -1 | tr -d '(')
    finding=$(("$WEAVE" verify --path "$WORK" --file "src/$file" --format json 2>/dev/null || true) |
        MUTATED_NAME="$mutated_name" python3 -c "
import json, os, sys
d = json.load(sys.stdin)
name = os.environ['MUTATED_NAME']
hit = any(f['check'] == 'phantom_symbols' and name in f['message'] for f in d['findings'])
print('yes' if hit else 'no')
")
    echo "| $file | $class | \`$mutated_name\` | $finding |"
    class_total[$class]=$(( ${class_total[$class]:-0} + 1 ))
    if [ "$finding" = "yes" ]; then
        class_hit[$class]=$(( ${class_hit[$class]:-0} + 1 ))
    fi

    python3 - "$target" "$new" "$old" <<'PY'
import sys
path, old, new = sys.argv[1], sys.argv[2], sys.argv[3]
text = open(path).read()
assert text.count(old) == 1, f"revert failed: {old!r} not found once in {path}"
open(path, "w").write(text.replace(old, new, 1))
PY
    (cd "$WORK" && "$WEAVE" index >/dev/null 2>&1)
done

echo
echo "### Recall by mutation class"
echo
echo "| Class | Recall |"
echo "| :--- | ---: |"
for class in nonexistent near_miss wrong_module_path; do
    echo "| $class | ${class_hit[$class]:-0}/${class_total[$class]:-0} |"
done
echo
echo "Limitations: n=2 mutations per class, one file, one language (Rust). The corpus has"
echo "no .git, so each mutation triggers a full (not incremental) reindex of the small"
echo "temp copy; that changes nothing about what the phantom check itself reports."
