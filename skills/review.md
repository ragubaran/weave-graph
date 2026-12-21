# review

Produce a risk-scored, developer-readable review artifact for a change that's ready to
post or push.

**Use this when**: a change is committed and you want a report for a human reviewer, not
just the raw impact data `weave blast` gives you.

**Use a sibling instead**: the change isn't made/committed yet — use [change](change.md).
A final local pre-push gate, no report needed — use [verify](verify.md).

**Edition**: `weave pr-review` and `weave policy lint` both require the `pr-review` and
`policy-lint` features — shipped only in the Custom tier (`weave-custom`). On the Standard
tier (`weave`), use `weave blast` instead (see [change](change.md)) — it has the same
impact data without the risk header, findings, or fail-on gate.

## Steps

1. Generate the report:
   ```
   weave pr-review --base <target-branch> [--format md|json|html] [--fail-on blocker|warning|info|never]
   ```
   `--fail-on` defaults to `blocker`. The report includes a risk header, the blast radius,
   and contract/policy/phantom-symbol findings. `--stack-base auto` scores a stacked
   branch against its nearest local ancestor instead of `--base`; `--lane <ref>` scores an
   additional parallel ref alongside the main report.

2. Branch on its exit code:
   - **0**: no unwaived finding at or above `--fail-on` — safe to post.
   - **non-zero**: at least one unwaived finding at or above the threshold. Read the
     finding list (printed with each finding's id) and either fix the issue or waive it
     explicitly: `--waive <id> --reason "<why>"`.

3. Run the complementary architecture-boundary gate:
   ```
   weave policy lint [--fail-on-masked] [--federated]
   ```
   Non-zero exit on any `.weave/policy.yaml` boundary violation. `--waive <rule-id>
   --reason "<why>"` waives one rule (requires the `allow-drift` role, same gate
   `weave pr-review --waive` uses).

4. Still run `weave verify` as a pre-flight before trusting either report above — see
   [verify](verify.md) for its exit-code branching (0 pass / 1 fail / 2 incomplete).
