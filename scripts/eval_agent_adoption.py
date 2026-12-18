#!/usr/bin/env python3
"""Agent-adoption protocol: the same coding tasks run twice against a real
model, once with the weave MCP tools available and once with only a plain
`read_file` tool, logging tool-call share, the API's own reported input
tokens, and pass/fail, with repeats for variance.

NOT RUN as part of this change: every call here is a real, billed request
to the Anthropic API. Review --dry-run's output and the task set below
before spending anything. Stdlib only (urllib, json, subprocess) — no new
Python dependency, and nothing here touches the Rust workspace or CI.

Usage:
    export ANTHROPIC_API_KEY=...
    weave index --path <repo>          # once, before running
    scripts/eval_agent_adoption.py --repo <repo> --model <model-id> --dry-run
    scripts/eval_agent_adoption.py --repo <repo> --model <model-id> --yes

Ground truth for each task's pass/fail check is author-asserted (a literal
substring expected in the model's final answer), not independently
re-derived — unlike the other P18 evaluations, this one is fundamentally
about the model's behavior, not a property of the indexed graph.
"""

import argparse
import json
import os
import statistics
import subprocess
import sys
import urllib.request
from dataclasses import dataclass, field
from pathlib import Path

ANTHROPIC_API_URL = "https://api.anthropic.com/v1/messages"
ANTHROPIC_VERSION = "2023-06-01"


# ---- Tasks -------------------------------------------------------------
# A worked example against this repo itself. Swap in your own tasks and
# `--repo` for a different corpus; keep each `expect` substring literal
# and something you've confirmed appears in a correct answer.
@dataclass
class Task:
    name: str
    prompt: str
    expect: str


TASKS = [
    Task(
        name="interface_signature",
        prompt=(
            "In this repository, what is the exact function signature of "
            "`edge_confidence` in the weave-graph-core crate? Answer with just "
            "the signature."
        ),
        expect="fn edge_confidence(kind: &str, resolution_kind: Option<&str>) -> Confidence",
    ),
    Task(
        name="interface_callers",
        prompt=(
            "In this repository, which function calls `strip_markers` in "
            "weave-graph-core's doc_comment.rs? Answer with just the function name."
        ),
        expect="doc_summary_above",
    ),
    Task(
        name="behavior_doc_comment",
        prompt=(
            "In this repository, in weave-graph-core's doc_comment.rs, does the "
            "function `comment_lines_above` include a blank line that appears "
            "directly above the target line? Answer yes or no and say why in one "
            "sentence."
        ),
        expect="no",
    ),
]


# ---- Baseline tool: plain file read, no indexed graph -------------------
def read_file_tool_schema():
    return {
        "name": "read_file",
        "description": "Read a file's full text by path, relative to the repo root.",
        "input_schema": {
            "type": "object",
            "properties": {"path": {"type": "string"}},
            "required": ["path"],
        },
    }


def read_file(repo: Path, path: str) -> str:
    # The model chooses `path`; confine it to `repo` so a prompt-injected
    # or misbehaving run can't read `../../etc/passwd`-style targets or
    # follow a symlink out of the repo.
    try:
        resolved = (repo / path).resolve()
        resolved.relative_to(repo.resolve())
    except (ValueError, OSError) as e:
        return f"error: path outside repo: {e}"
    try:
        return resolved.read_text()
    except OSError as e:
        return f"error: {e}"


# ---- weave MCP client: drives the real `weave serve --mcp` stdio server ---
class WeaveMcp:
    def __init__(self, weave_bin: str, repo: Path):
        # Resolve before applying cwd=repo: a relative executable path
        # resolved against the child's cwd, instead of the one the user
        # typed it relative to, would silently run a different binary —
        # or, if `--repo` points at an untrusted checkout, one planted there.
        resolved_bin = Path(weave_bin).resolve()
        if resolved_bin.is_relative_to(repo.resolve()):
            raise ValueError(f"refusing to run a weave binary from inside --repo: {resolved_bin}")
        # The weave MCP server has no use for API credentials; keep them
        # out of its environment rather than inheriting the parent's.
        child_env = {k: v for k, v in os.environ.items() if "ANTHROPIC" not in k}
        self.proc = subprocess.Popen(
            [str(resolved_bin), "serve", "--mcp"],
            cwd=repo,
            env=child_env,
            stdin=subprocess.PIPE,
            stdout=subprocess.PIPE,
            stderr=subprocess.PIPE,
            text=True,
            bufsize=1,
        )
        self._id = 0
        self._send("initialize", {"protocolVersion": "2025-06-18"})
        self._notify("notifications/initialized", {})
        self.tools = self._send("tools/list", {})["result"]["tools"]

    def _next_id(self) -> int:
        self._id += 1
        return self._id

    def _write(self, message: dict) -> None:
        self.proc.stdin.write(json.dumps(message) + "\n")
        self.proc.stdin.flush()

    def _send(self, method: str, params: dict) -> dict:
        msg_id = self._next_id()
        self._write({"jsonrpc": "2.0", "id": msg_id, "method": method, "params": params})
        line = self.proc.stdout.readline()
        if not line:
            raise RuntimeError(f"weave serve --mcp exited: {self.proc.stderr.read()}")
        return json.loads(line)

    def _notify(self, method: str, params: dict) -> None:
        self._write({"jsonrpc": "2.0", "method": method, "params": params})

    def call(self, name: str, arguments: dict) -> str:
        result = self._send("tools/call", {"name": name, "arguments": arguments})["result"]
        return "\n".join(c.get("text", "") for c in result.get("content", []))

    def close(self) -> None:
        self.proc.stdin.close()
        self.proc.wait(timeout=5)


# ---- Minimal Anthropic Messages API client, stdlib only ------------------
def anthropic_call(api_key: str, model: str, messages: list, tools: list) -> dict:
    body = json.dumps(
        {"model": model, "max_tokens": 1024, "messages": messages, "tools": tools}
    ).encode()
    req = urllib.request.Request(
        ANTHROPIC_API_URL,
        data=body,
        headers={
            "x-api-key": api_key,
            "anthropic-version": ANTHROPIC_VERSION,
            "content-type": "application/json",
        },
    )
    with urllib.request.urlopen(req) as resp:
        return json.load(resp)


@dataclass
class RunResult:
    passed: bool
    input_tokens: int
    tool_calls: list = field(default_factory=list)


def run_task(
    api_key: str,
    model: str,
    task: Task,
    tools: list,
    call_tool,
    max_turns: int,
) -> RunResult:
    messages = [{"role": "user", "content": task.prompt}]
    input_tokens = 0
    tool_calls: list = []
    for _ in range(max_turns):
        response = anthropic_call(api_key, model, messages, tools)
        input_tokens += response["usage"]["input_tokens"]
        content = response["content"]
        messages.append({"role": "assistant", "content": content})
        tool_uses = [b for b in content if b["type"] == "tool_use"]
        if not tool_uses:
            final_text = "".join(b.get("text", "") for b in content if b["type"] == "text")
            passed = task.expect.lower() in final_text.lower()
            return RunResult(passed, input_tokens, tool_calls)
        results = []
        for use in tool_uses:
            tool_calls.append(use["name"])
            output = call_tool(use["name"], use["input"])
            results.append(
                {"type": "tool_result", "tool_use_id": use["id"], "content": output}
            )
        messages.append({"role": "user", "content": results})
    return RunResult(False, input_tokens, tool_calls)


def median(values: list) -> float:
    return statistics.median(values) if values else 0.0


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    parser.add_argument("--repo", required=True, help="Already `weave index`-ed repo to run tasks against")
    parser.add_argument("--model", required=True, help="Anthropic model id, e.g. claude-haiku-4-5")
    parser.add_argument("--weave-bin", default="target/release/weave")
    parser.add_argument("--repeats", type=int, default=3)
    parser.add_argument("--max-turns", type=int, default=6)
    parser.add_argument("--api-key-env", default="ANTHROPIC_API_KEY")
    parser.add_argument("--dry-run", action="store_true", help="Print the plan and exit; no API calls")
    parser.add_argument("--yes", action="store_true", help="Required to actually spend money")
    args = parser.parse_args()

    repo = Path(args.repo).resolve()
    planned_calls = len(TASKS) * args.repeats * 2 * args.max_turns
    print(f"Repo: {repo}")
    print(f"Model: {args.model}")
    print(f"Tasks: {len(TASKS)}, repeats: {args.repeats}, variants: 2 (weave, baseline)")
    print(f"Worst-case API calls: up to {planned_calls} (fewer if tasks finish early)")
    for t in TASKS:
        print(f"  - {t.name}: {t.prompt[:70]}...")

    if args.dry_run:
        print("\n--dry-run: not calling the API.")
        return 0
    if not args.yes:
        print("\nRefusing to spend money without --yes. Re-run with --dry-run first.", file=sys.stderr)
        return 2

    api_key = os.environ.get(args.api_key_env)
    if not api_key:
        print(f"missing ${args.api_key_env}", file=sys.stderr)
        return 2

    mcp = WeaveMcp(args.weave_bin, repo)
    weave_tools = [
        {k: v for k, v in t.items() if k in ("name", "description", "input_schema")}
        for t in mcp.tools
    ]
    baseline_tools = [read_file_tool_schema()]

    def call_weave_tool(name: str, arguments: dict) -> str:
        return mcp.call(name, arguments)

    def call_baseline_tool(name: str, arguments: dict) -> str:
        assert name == "read_file"
        return read_file(repo, arguments["path"])

    rows = []
    for task in TASKS:
        for variant, tools, call_tool in [
            ("with_weave", weave_tools, call_weave_tool),
            ("baseline", baseline_tools, call_baseline_tool),
        ]:
            results = [
                run_task(api_key, args.model, task, tools, call_tool, args.max_turns)
                for _ in range(args.repeats)
            ]
            passed = sum(r.passed for r in results)
            tokens = median([r.input_tokens for r in results])
            calls = median([len(r.tool_calls) for r in results])
            weave_share = (
                sum(1 for r in results for c in r.tool_calls if c.startswith("weave_"))
                / max(1, sum(len(r.tool_calls) for r in results))
            )
            rows.append((task.name, variant, passed, args.repeats, tokens, calls, weave_share))
            print(f"{task.name}/{variant}: {passed}/{args.repeats} passed, "
                  f"median {tokens:.0f} input tokens, median {calls:.0f} tool calls")

    mcp.close()

    print("\n| Task | Variant | Pass rate | Median input tokens | Median tool calls | weave-tool share |")
    print("| :--- | :--- | ---: | ---: | ---: | ---: |")
    for name, variant, passed, repeats, tokens, calls, share in rows:
        print(f"| {name} | {variant} | {passed}/{repeats} | {tokens:.0f} | {calls:.0f} | {share:.0%} |")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
