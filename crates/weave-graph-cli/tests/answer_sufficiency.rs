//! Can an agent answer an interface question from tool output alone,
//! without an LLM judge? Ground truth is re-derived independently from
//! raw source bytes and lexical scans — never from weave's own
//! `Node.signature` field or its own edge resolution — so this cannot
//! pass merely because the tool agrees with itself.
//!
//! Runs in normal CI (fast, deterministic, no process spawning beyond the
//! `weave` binary, no network).

use std::path::{Path, PathBuf};

use assert_cmd::Command;
use weave_graph_core::{Node, Storage};
use weave_graph_mcp::{FileApiArgs, TraceCallsArgs, weave_file_api, weave_trace_calls};
use weave_graph_store_sqlite::SqliteStorage;

fn fixtures_dir() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../weave-graph-parse/tests/fixtures")
}

fn copy_tree(from: &Path, to: &Path) {
    for entry in std::fs::read_dir(from).unwrap() {
        let entry = entry.unwrap();
        let dest = to.join(entry.file_name());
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

/// Call-shaped `IDENT(` tokens in `text`, minus a small cross-language
/// keyword stoplist. A lexical proxy, not a parser: expect noise.
fn call_shaped_identifiers(text: &str) -> Vec<String> {
    const STOP: &[&str] = &[
        "if", "for", "while", "switch", "catch", "return", "function", "def", "class", "match",
        "case", "fn", "let", "impl", "struct", "enum", "pub", "mod", "use", "else", "loop",
        "async", "await", "trait", "type", "const", "static", "super", "self", "Self", "dyn",
        "unsafe", "in", "as", "where", "move", "when", "do", "try",
    ];
    let bytes = text.as_bytes();
    let mut out = Vec::new();
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i].is_ascii_alphabetic() || bytes[i] == b'_' {
            let start = i;
            while i < bytes.len() && (bytes[i].is_ascii_alphanumeric() || bytes[i] == b'_') {
                i += 1;
            }
            let ident = &text[start..i];
            if bytes.get(i) == Some(&b'(') && !STOP.contains(&ident) {
                out.push(ident.to_string());
            }
        } else {
            i += 1;
        }
    }
    out
}

fn collapse(s: &str) -> String {
    s.split_whitespace().collect::<Vec<_>>().join(" ")
}

struct Task {
    symbol: String,
    path: String,
    line_start: u32,
    line_end: u32,
}

#[test]
fn answer_sufficiency_on_parse_fixtures() {
    let dir = tempfile::tempdir().unwrap();
    copy_tree(&fixtures_dir(), dir.path());
    index(dir.path());

    let storage = SqliteStorage::open_read_only(&dir.path().join(".weave/graph.db")).unwrap();
    let nodes: Vec<Node> = storage.all_nodes().unwrap();
    let mut seen: std::collections::HashMap<&str, usize> = std::collections::HashMap::new();
    for n in &nodes {
        *seen.entry(n.symbol.as_str()).or_default() += 1;
    }
    let mut tasks: Vec<Task> = nodes
        .iter()
        .filter(|n| matches!(n.kind.as_str(), "function" | "method" | "fn"))
        .filter(|n| seen[n.symbol.as_str()] == 1 && n.line_end > n.line_start)
        .map(|n| Task {
            symbol: n.symbol.clone(),
            path: n.path.clone(),
            line_start: n.line_start,
            line_end: n.line_end,
        })
        .collect();
    tasks.sort_by(|a, b| (&a.path, a.line_start).cmp(&(&b.path, b.line_start)));
    assert!(!tasks.is_empty(), "fixtures produced no measurable symbols");

    let mut sig_ok = 0usize;
    let mut callers_ok = 0usize;
    let mut callees_ok = 0usize;
    let total = tasks.len();

    for task in &tasks {
        let text = std::fs::read_to_string(dir.path().join(&task.path)).unwrap();
        let lines: Vec<&str> = text.lines().collect();

        // Signature: the literal declaration line, re-read from disk —
        // never weave's own `Node.signature` field — must appear (modulo
        // whitespace) in what weave_file_api renders.
        let Some(decl_line) = lines.get(task.line_start as usize - 1) else {
            continue;
        };
        // weave's signature field stops before the body, so a same-line
        // opening brace must be stripped before comparing.
        let ground_truth_sig = collapse(decl_line.trim_end().trim_end_matches('{').trim_end());
        let cards = weave_file_api(
            &storage,
            FileApiArgs {
                paths: &[&task.path],
                docs_root: None,
                max_tokens: None,
            },
            None,
        );
        let rendered_signature = cards
            .cards
            .first()
            .and_then(|c| c.symbols.iter().find(|s| s.symbol == task.symbol))
            .map(|s| collapse(&s.signature))
            .unwrap_or_default();
        if !ground_truth_sig.trim().is_empty() && rendered_signature.contains(&ground_truth_sig) {
            sig_ok += 1;
        }

        // Callers/callees: lexical scan of the whole corpus / the body
        // span, independent of weave's own edge resolution.
        let body: String = lines
            .get(task.line_start as usize - 1..task.line_end as usize)
            .unwrap_or(&[])
            .join("\n");
        let ground_truth_has_callees = call_shaped_identifiers(&body)
            .iter()
            .any(|name| name != &task.symbol);
        let other_files_mention_call = nodes
            .iter()
            .map(|n| n.path.as_str())
            .collect::<std::collections::HashSet<_>>()
            .iter()
            .filter(|&&p| p != task.path)
            .any(|&p| {
                std::fs::read_to_string(dir.path().join(p))
                    .map(|t| t.contains(&format!("{}(", task.symbol)))
                    .unwrap_or(false)
            });

        let trace = weave_trace_calls(
            &storage,
            &weave_graph_core::CsrGraph::load(&storage).unwrap(),
            TraceCallsArgs {
                symbol: &task.symbol,
                depth: 1,
                max_tokens: None,
                precise_only: false,
            },
            None,
        );
        let reports_incoming = !trace.text.contains("incoming (0):");
        let reports_outgoing = !trace.text.contains("outgoing (0):");
        if reports_incoming == other_files_mention_call {
            callers_ok += 1;
        }
        if reports_outgoing == ground_truth_has_callees {
            callees_ok += 1;
        }
    }

    println!("\n### Answer sufficiency, parse fixtures ({total} symbols)\n");
    println!("| Question | Answerable from tool output alone |");
    println!("| :--- | ---: |");
    println!("| Signature matches the real declaration line | {sig_ok}/{total} |");
    println!(
        "| Caller presence matches a lexical scan of the rest of the corpus | {callers_ok}/{total} |"
    );
    println!(
        "| Callee presence matches a lexical scan of the function body | {callees_ok}/{total} |"
    );
    println!(
        "\nLimitation: caller/callee ground truth is a lexical `name(` scan, not a parser — it \
         can both over- and under-count relative to true call sites."
    );
}
