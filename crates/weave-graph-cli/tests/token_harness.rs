//! Per-request token measurement of the MCP surface against two offline
//! BPE tokenizers. Numbers print with `--nocapture`; the workspace corpus
//! run is ignored by default because it indexes this whole repository.

use std::path::{Path, PathBuf};

use assert_cmd::Command;
use serde_json::{Value, json};
use tiktoken_rs::CoreBPE;

use weave_graph_core::{Node, Storage};
use weave_graph_mcp::McpHandler;
use weave_graph_store_sqlite::SqliteStorage;

struct Tokenizers {
    cl100k: CoreBPE,
    o200k: CoreBPE,
}

#[derive(Clone, Copy, Default)]
struct Count {
    estimate: usize,
    words: usize,
    bytes: usize,
    lines: usize,
    cl100k: usize,
    o200k: usize,
}

impl Count {
    fn bpe(self) -> usize {
        self.cl100k.max(self.o200k)
    }
}

impl std::ops::Add for Count {
    type Output = Count;
    fn add(self, other: Count) -> Count {
        Count {
            estimate: self.estimate + other.estimate,
            words: self.words + other.words,
            bytes: self.bytes + other.bytes,
            lines: self.lines + other.lines,
            cl100k: self.cl100k + other.cl100k,
            o200k: self.o200k + other.o200k,
        }
    }
}

impl Tokenizers {
    fn new() -> Self {
        Self {
            cl100k: tiktoken_rs::cl100k_base().unwrap(),
            o200k: tiktoken_rs::o200k_base().unwrap(),
        }
    }

    // Same whitespace split as the MCP crate's `estimate_tokens`.
    fn count(&self, text: &str) -> Count {
        Count {
            estimate: weave_graph_mcp::estimate_tokens(text),
            words: text.split_whitespace().count(),
            bytes: text.len(),
            lines: text.lines().count(),
            cl100k: self.cl100k.encode_ordinary(text).len(),
            o200k: self.o200k.encode_ordinary(text).len(),
        }
    }
}

/// One symbol-level task: what an agent reads without weave, and what
/// each weave tool returns for the same symbol.
struct Row {
    full_file: Count,
    grep: Count,
    file_api: Count,
    span: Count,
    trace: Count,
    trace1: Count,
    impact: Count,
    explore: Count,
    imports_baseline: Count,
    imports_tool: Count,
}

fn copy_tree(from: &Path, to: &Path) {
    for entry in std::fs::read_dir(from).unwrap() {
        let entry = entry.unwrap();
        let name = entry.file_name();
        if name.to_string_lossy().starts_with('.') || name == "target" {
            continue;
        }
        let dest = to.join(&name);
        if entry.file_type().unwrap().is_dir() {
            std::fs::create_dir_all(&dest).unwrap();
            copy_tree(&entry.path(), &dest);
        } else {
            std::fs::copy(entry.path(), dest).unwrap();
        }
    }
}

fn index(root: &Path) {
    for args in [&["init", "--mode", "single"][..], &["index"]] {
        Command::cargo_bin("weave")
            .unwrap()
            .current_dir(root)
            .args(args)
            .assert()
            .success();
    }
}

fn rpc(handler: &McpHandler, method: &str, params: Value) -> Value {
    let msg = json!({"jsonrpc": "2.0", "id": 1, "method": method, "params": params});
    handler
        .handle_message(&msg.to_string())
        .unwrap()
        .result
        .unwrap()
}

fn tool_text(handler: &McpHandler, name: &str, arguments: Value) -> String {
    let result = rpc(
        handler,
        "tools/call",
        json!({"name": name, "arguments": arguments}),
    );
    result["content"]
        .as_array()
        .unwrap()
        .iter()
        .filter_map(|c| c["text"].as_str())
        .collect::<Vec<_>>()
        .join("\n")
}

/// Every text file under `root` (minus `.weave`), as `(relative path, text)`.
fn corpus_files(root: &Path) -> Vec<(String, String)> {
    let mut stack = vec![root.to_path_buf()];
    let mut files = Vec::new();
    while let Some(dir) = stack.pop() {
        for entry in std::fs::read_dir(&dir).unwrap() {
            let path = entry.unwrap().path();
            if path.file_name().is_some_and(|n| n == ".weave") {
                continue;
            }
            if path.is_dir() {
                stack.push(path);
            } else if let Ok(text) = std::fs::read_to_string(&path) {
                let rel = path.strip_prefix(root).unwrap().to_string_lossy();
                files.push((rel.replace('\\', "/"), text));
            }
        }
    }
    files.sort();
    files
}

/// What `grep -rn <name>` would print: every line mentioning the name.
fn grep_output(files: &[(String, String)], name: &str) -> String {
    files
        .iter()
        .flat_map(|(path, text)| {
            text.lines()
                .enumerate()
                .filter(|(_, line)| line.contains(name))
                .map(move |(i, line)| format!("{path}:{}:{line}", i + 1))
        })
        .collect::<Vec<_>>()
        .join("\n")
}

/// Functions and methods with a symbol name unique in the corpus (so the
/// tools resolve the intended node), spread evenly across files.
fn pick_tasks(nodes: Vec<Node>, keep: impl Fn(&Node) -> bool, want: usize) -> Vec<Node> {
    let mut seen = std::collections::HashMap::<String, usize>::new();
    for n in &nodes {
        *seen.entry(n.symbol.clone()).or_default() += 1;
    }
    let mut picked: Vec<Node> = nodes
        .into_iter()
        .filter(|n| matches!(n.kind.as_str(), "function" | "method" | "fn"))
        .filter(|n| seen[&n.symbol] == 1 && n.line_end > n.line_start && keep(n))
        .collect();
    picked.sort_by(|a, b| (&a.path, a.line_start).cmp(&(&b.path, b.line_start)));
    let step = (picked.len() / want.max(1)).max(1);
    picked.into_iter().step_by(step).take(want).collect()
}

/// What `weave_imports` saves: without it, an agent reads the full source of
/// every file this one resolves an `IMPORTS` edge to, just to see what's
/// callable; with it, one call returns only their signatures (GRAPH-06/P19.12).
fn imports_counts(
    tok: &Tokenizers,
    handler: &McpHandler,
    storage: &dyn Storage,
    nodes: &[Node],
    files: &[(String, String)],
    path: &str,
) -> (Count, Count) {
    let tool = tok.count(&tool_text(handler, "weave_imports", json!({"path": path})));
    let anchor = nodes
        .iter()
        .find(|n| n.path == path && n.symbol == "<module>");
    let baseline = anchor.map_or(Count::default(), |a| {
        let mut targets: Vec<String> = storage
            .get_edges(a.id)
            .unwrap()
            .into_iter()
            .filter(|e| e.kind == "IMPORTS")
            .filter_map(|e| storage.get_node(e.target_id).unwrap())
            .map(|n| n.path)
            .collect();
        targets.sort();
        targets.dedup();
        targets
            .iter()
            .filter_map(|p| files.iter().find(|(fp, _)| fp == p))
            .map(|(_, text)| tok.count(text))
            .fold(Count::default(), |a, b| a + b)
    });
    (baseline, tool)
}

fn measure_task(
    tok: &Tokenizers,
    handler: &McpHandler,
    storage: &dyn Storage,
    nodes: &[Node],
    files: &[(String, String)],
    node: &Node,
) -> Row {
    let text = &files.iter().find(|(p, _)| *p == node.path).unwrap().1;
    let span: Vec<&str> = text
        .lines()
        .skip(node.line_start as usize - 1)
        .take((node.line_end - node.line_start + 1) as usize)
        .collect();
    let short = node
        .symbol
        .rsplit(['.', ':'])
        .next()
        .unwrap_or(&node.symbol);
    let symbol = json!({"symbol": node.symbol});
    let (imports_baseline, imports_tool) =
        imports_counts(tok, handler, storage, nodes, files, &node.path);
    Row {
        full_file: tok.count(text),
        grep: tok.count(&grep_output(files, short)),
        file_api: tok.count(&tool_text(
            handler,
            "weave_file_api",
            json!({"paths": [node.path]}),
        )),
        span: tok.count(&span.join("\n")),
        trace: tok.count(&tool_text(
            handler,
            "weave_trace_calls",
            json!({"symbol": node.symbol, "depth": 2}),
        )),
        trace1: tok.count(&tool_text(
            handler,
            "weave_trace_calls",
            json!({"symbol": node.symbol, "depth": 1}),
        )),
        impact: tok.count(&tool_text(handler, "weave_impact_radius", symbol.clone())),
        explore: tok.count(&tool_text(handler, "weave_explore", symbol)),
        imports_baseline,
        imports_tool,
    }
}

fn median(mut values: Vec<f64>) -> f64 {
    values.sort_by(f64::total_cmp);
    match values.len() {
        0 => 0.0,
        n if n % 2 == 1 => values[n / 2],
        n => (values[n / 2 - 1] + values[n / 2]) / 2.0,
    }
}

/// `(label, calls, baseline, calls, weave)` per task type, cl100k tokens.
fn report_tasks(corpus: &str, rows: &[Row]) {
    type Pick = fn(&Row) -> Count;
    let types: [(&str, usize, Pick, usize, Pick); 5] = [
        (
            "read one function",
            1,
            |r| r.full_file,
            2,
            |r| r.file_api + r.span,
        ),
        ("who calls it (depth 2)", 1, |r| r.grep, 1, |r| r.trace),
        ("who calls it (depth 1)", 1, |r| r.grep, 1, |r| r.trace1),
        (
            "orient on it",
            2,
            |r| r.full_file + r.grep,
            1,
            |r| r.explore,
        ),
        (
            "list what a file imports",
            1,
            |r| r.imports_baseline,
            1,
            |r| r.imports_tool,
        ),
    ];
    println!(
        "\n### {corpus}: {} tasks (median cl100k / o200k tokens)\n",
        rows.len()
    );
    println!("| Task | Without weave (calls) | With weave (calls) | weave / without |");
    println!("| :--- | ---: | ---: | ---: |");
    for (label, base_calls, base, weave_calls, with) in types {
        let col = |f: Pick, pick: fn(Count) -> usize| {
            median(rows.iter().map(|r| pick(f(r)) as f64).collect())
        };
        let ratio = median(
            rows.iter()
                .map(|r| with(r).cl100k as f64 / base(r).cl100k.max(1) as f64)
                .collect(),
        );
        println!(
            "| {label} | {:.0} / {:.0} ({base_calls}) | {:.0} / {:.0} ({weave_calls}) | {ratio:.2} |",
            col(base, |c| c.cl100k),
            col(base, |c| c.o200k),
            col(with, |c| c.cl100k),
            col(with, |c| c.o200k),
        );
    }
    let impact = median(rows.iter().map(|r| r.impact.cl100k as f64).collect());
    println!("\n`weave_impact_radius` (callers) median response: {impact:.0} cl100k tokens.");
}

/// How each estimator compares with the larger of the two BPE counts.
fn report_estimators(samples: &[Count]) {
    type Estimate = fn(&Count) -> usize;
    let estimators: [(&str, Estimate); 10] = [
        ("estimate_tokens (shipped)", |c| c.estimate),
        ("bytes / 2.5 + lines", |c| {
            (2 * c.bytes).div_ceil(5) + c.lines
        }),
        ("(bytes / 3 + lines) x 1.2", |c| {
            (6 * (c.bytes.div_ceil(3) + c.lines)).div_ceil(5)
        }),
        ("words", |c| c.words),
        ("bytes / 4", |c| c.bytes.div_ceil(4)),
        ("bytes / 3", |c| c.bytes.div_ceil(3)),
        ("bytes / 2.5", |c| (2 * c.bytes).div_ceil(5)),
        ("bytes / 4 + lines", |c| c.bytes.div_ceil(4) + c.lines),
        ("bytes / 3 + lines", |c| c.bytes.div_ceil(3) + c.lines),
        ("words + bytes / 4", |c| c.words + c.bytes.div_ceil(4)),
    ];
    println!(
        "\n### Estimator vs max(cl100k, o200k), {} samples\n",
        samples.len()
    );
    println!("| Estimator | Upper bound in | Median estimate / BPE | Min | Max |");
    println!("| :--- | ---: | ---: | ---: | ---: |");
    for (label, estimate) in estimators {
        let ratios: Vec<f64> = samples
            .iter()
            .filter(|c| c.bpe() > 0)
            .map(|c| estimate(c) as f64 / c.bpe() as f64)
            .collect();
        let bounded = ratios.iter().filter(|r| **r >= 1.0).count();
        let (lo, hi) = ratios
            .iter()
            .fold((f64::MAX, 0.0f64), |(lo, hi), r| (lo.min(*r), hi.max(*r)));
        println!(
            "| {label} | {bounded}/{} | {:.2} | {lo:.2} | {hi:.2} |",
            ratios.len(),
            median(ratios.clone()),
        );
    }
}

fn fixed_cost(tok: &Tokenizers, handler: &McpHandler) -> (Count, Count) {
    let init = rpc(handler, "initialize", json!({}));
    let tools = rpc(handler, "tools/list", json!({}));
    (
        tok.count(init["instructions"].as_str().unwrap()),
        tok.count(&tools["tools"].to_string()),
    )
}

/// Indexes `root`, runs every task, prints the report, and returns every
/// measured text's counts for the estimator checks.
fn run_corpus(corpus: &str, root: &Path, keep: impl Fn(&Node) -> bool, want: usize) -> Vec<Count> {
    index(root);
    let db = root.join(".weave").join("graph.db");
    let storage = SqliteStorage::open_read_only(&db).unwrap();
    let nodes = storage.all_nodes().unwrap();
    let handler = McpHandler::open(&db)
        .unwrap()
        .with_weave_dir(root.join(".weave"));
    let tok = Tokenizers::new();
    let files = corpus_files(root);
    let tasks = pick_tasks(nodes.clone(), keep, want);
    assert!(!tasks.is_empty(), "{corpus}: no measurable symbols");

    let rows: Vec<Row> = tasks
        .iter()
        .map(|n| measure_task(&tok, &handler, &storage, &nodes, &files, n))
        .collect();
    report_tasks(corpus, &rows);
    let (instructions, tools) = fixed_cost(&tok, &handler);
    println!(
        "Per-request fixed cost: `instructions` {} cl100k / {} o200k, `tools/list` {} cl100k / {} o200k.",
        instructions.cl100k, instructions.o200k, tools.cl100k, tools.o200k
    );
    assert_fixed_cost_within_budget(instructions, tools);
    let mut samples = vec![instructions, tools];
    for r in &rows {
        samples.extend([
            r.full_file,
            r.grep,
            r.file_api,
            r.span,
            r.trace,
            r.impact,
            r.explore,
            r.imports_baseline,
            r.imports_tool,
        ]);
    }
    samples
}

fn assert_estimate_is_an_upper_bound(samples: &[Count]) {
    for c in samples {
        assert!(
            c.estimate >= c.cl100k.max(c.o200k),
            "estimate_tokens {} undercounted BPE ({} cl100k / {} o200k, {} bytes)",
            c.estimate,
            c.cl100k,
            c.o200k,
            c.bytes
        );
    }
}

/// Tripwires, not targets: the tool definitions and `instructions` are
/// sent with every request, so doubling either is a regression. Headroom
/// covers the all-features build, which lists more tools.
const TOOLS_LIST_BUDGET: usize = 2_000;
const INSTRUCTIONS_BUDGET: usize = 200;

fn assert_fixed_cost_within_budget(instructions: Count, tools: Count) {
    assert!(
        tools.bpe() <= TOOLS_LIST_BUDGET,
        "tools/list is {} tokens (budget {TOOLS_LIST_BUDGET})",
        tools.bpe()
    );
    assert!(
        instructions.bpe() <= INSTRUCTIONS_BUDGET,
        "instructions is {} tokens (budget {INSTRUCTIONS_BUDGET})",
        instructions.bpe()
    );
}

fn workspace_crates() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("..")
}

#[test]
fn fixture_corpus_token_report() {
    let dir = tempfile::tempdir().unwrap();
    copy_tree(
        &workspace_crates().join("weave-graph-parse/tests/fixtures"),
        dir.path(),
    );
    let samples = run_corpus("parse fixtures", dir.path(), |_| true, 30);
    assert_estimate_is_an_upper_bound(&samples);
    report_estimators(&samples);
}

#[test]
#[ignore = "indexes this whole workspace; run with --ignored --nocapture"]
fn workspace_corpus_token_report() {
    let dir = tempfile::tempdir().unwrap();
    copy_tree(&workspace_crates(), dir.path());
    let is_source = |n: &Node| {
        n.path.contains("/src/") && !n.path.contains("/tests/") && !n.path.ends_with("tests.rs")
    };
    let samples = run_corpus("weave-graph crates/", dir.path(), is_source, 40);
    assert_estimate_is_an_upper_bound(&samples);
    report_estimators(&samples);
}
