use super::*;
use crate::tools::{FileApiArgs, estimate_tokens};
use weave_graph_core::{Node, Storage};
use weave_graph_store_sqlite::SqliteStorage;

fn node(path: &str, symbol: &str, line: u32) -> Node {
    Node {
        id: 0,
        repo_id: "r".into(),
        path: path.into(),
        symbol: symbol.into(),
        kind: "function".into(),
        line_start: line,
        line_end: line + 4,
        signature: format!("fn {symbol}()"),
    }
}

#[test]
fn returns_only_requested_file_symbols() {
    let mut storage = SqliteStorage::open_in_memory().unwrap();
    storage.upsert_node(&node("a.rs", "fn_a", 1)).unwrap();
    storage.upsert_node(&node("b.rs", "fn_b", 1)).unwrap();
    storage.upsert_node(&node("a.rs", "fn_c", 10)).unwrap();

    let result = weave_file_api(
        &storage,
        FileApiArgs {
            paths: &["a.rs"],
            docs_root: None,
            max_tokens: None,
        },
        None,
    );
    assert_eq!(result.cards.len(), 1);
    assert_eq!(result.cards[0].path, "a.rs");
    assert_eq!(result.cards[0].symbols.len(), 2);
}

#[test]
fn symbols_are_ordered_by_span() {
    let mut storage = SqliteStorage::open_in_memory().unwrap();
    storage.upsert_node(&node("a.rs", "fn_b", 20)).unwrap();
    storage.upsert_node(&node("a.rs", "fn_a", 1)).unwrap();

    let result = weave_file_api(
        &storage,
        FileApiArgs {
            paths: &["a.rs"],
            docs_root: None,
            max_tokens: None,
        },
        None,
    );
    assert_eq!(result.cards[0].symbols[0].symbol, "fn_a");
    assert_eq!(result.cards[0].symbols[1].symbol, "fn_b");
}

#[test]
fn missing_path_returns_empty_card() {
    let mut storage = SqliteStorage::open_in_memory().unwrap();
    storage.upsert_node(&node("a.rs", "fn_a", 1)).unwrap();

    let result = weave_file_api(
        &storage,
        FileApiArgs {
            paths: &["missing.rs"],
            docs_root: None,
            max_tokens: None,
        },
        None,
    );
    assert_eq!(result.cards.len(), 1);
    assert!(result.cards[0].symbols.is_empty());
}

#[test]
fn rbac_masked_files_report_redacted_symbols_not_an_empty_card() {
    let mut storage = SqliteStorage::open_in_memory().unwrap();
    storage
        .upsert_node(&node("src/payment/core.rs", "charge_card", 1))
        .unwrap();

    let mask = |n: &Node| Node {
        id: n.id,
        repo_id: n.repo_id.clone(),
        path: "<rbac: hidden>".to_string(),
        symbol: "<rbac: hidden>".to_string(),
        kind: "<rbac: hidden>".to_string(),
        line_start: 0,
        line_end: 0,
        signature: String::new(),
    };
    let result = weave_file_api(
        &storage,
        FileApiArgs {
            paths: &["src/payment/core.rs"],
            docs_root: None,
            max_tokens: None,
        },
        Some(&mask),
    );
    assert_eq!(result.cards.len(), 1);
    assert_eq!(result.cards[0].path, "src/payment/core.rs");
    assert_eq!(
        result.cards[0].symbols.len(),
        1,
        "the real symbol count survives masking"
    );
    assert_eq!(result.cards[0].symbols[0].symbol, "<rbac: hidden>");
    assert_eq!(result.cards[0].symbols[0].signature, "");
}

// ─── token-budgeted shedding tiers ───────────────────────────

#[test]
fn render_cards_sheds_to_names_then_counts_on_overflow() {
    let card = WiringCard {
        path: "big.rs".into(),
        symbols: (0..30)
            .map(|i| SymbolEntry {
                kind: "function".into(),
                symbol: format!("fn_symbol_{i:02}"),
                span: "L1-2".into(),
                signature: format!("fn fn_symbol_{i}(a: u32, b: u64) -> u64 {{ x }}"),
                doc: String::new(),
            })
            .collect(),
    };

    // No budget: every span plus its signature.
    let full = render_cards(std::slice::from_ref(&card), None);
    assert!(full.contains("  fn_symbol_00 [function] L1-2  fn fn_symbol_0(a: u32"));

    // Comfortable budget keeps the full cards.
    let roomy = render_cards(std::slice::from_ref(&card), Some(5000));
    assert_eq!(full, roomy);

    // Exactly the span-only size drops signatures but keeps every span.
    let span_only = estimate_tokens(&card_lines(std::slice::from_ref(&card), false, false));
    let spans = render_cards(std::slice::from_ref(&card), Some(span_only));
    assert!(
        spans.contains("  fn_symbol_29 [function] L1-2\n"),
        "{spans}"
    );
    assert!(!spans.contains("(a: u32"), "signatures shed: {spans}");

    // Tight budget sheds to per-file symbol names.
    let shed = render_cards(std::slice::from_ref(&card), Some(span_only / 2));
    assert!(shed.contains("big.rs: "), "{shed}");
    assert!(!shed.contains("[function]"), "card detail shed: {shed}");
    assert!(estimate_tokens(&shed) <= span_only / 2, "{shed}");

    // Still over -> per-file counts.
    let counts = render_cards(std::slice::from_ref(&card), Some(10));
    assert_eq!(counts, "big.rs: 30 symbols\n", "{counts}");
}

fn single_card(signature: String) -> WiringCard {
    WiringCard {
        path: "a.rs".into(),
        symbols: vec![SymbolEntry {
            kind: "struct".into(),
            symbol: "Wide".into(),
            span: "L1-90".into(),
            signature,
            doc: String::new(),
        }],
    }
}

#[test]
fn long_signatures_are_capped_with_an_ellipsis() {
    let long = format!("struct Wide {{ {} }}", "field: u32, ".repeat(40));
    let text = render_cards(&[single_card(long)], None);
    let rendered = text.lines().nth(1).unwrap();
    let signature = rendered.split("  ").nth(2).unwrap();
    assert!(signature.ends_with('…'), "{rendered}");
    assert_eq!(signature.chars().count(), SIGNATURE_CHARS + 1);
}

#[test]
fn empty_signature_renders_the_bare_span_line() {
    let text = render_cards(&[single_card(String::new())], None);
    assert_eq!(text, "a.rs:\n  Wide [struct] L1-90\n");
}

// ─── doc summaries ───────────────────────────────────────────

fn doc_node(path: &str, symbol: &str, line: u32) -> Node {
    Node {
        line_end: line,
        ..node(path, symbol, line)
    }
}

fn docs_storage(path: &str) -> SqliteStorage {
    let mut storage = SqliteStorage::open_in_memory().unwrap();
    storage.upsert_node(&doc_node(path, "add", 2)).unwrap();
    storage.upsert_node(&doc_node(path, "bare", 5)).unwrap();
    storage
}

fn cards(
    storage: &SqliteStorage,
    path: &str,
    docs_root: Option<&std::path::Path>,
    mask: Option<&dyn Fn(&Node) -> Node>,
) -> Vec<SymbolEntry> {
    let args = FileApiArgs {
        paths: &[path],
        docs_root,
        max_tokens: None,
    };
    weave_file_api(storage, args, mask).cards.remove(0).symbols
}

const DOCUMENTED: &str = "/// Adds one. Extra detail.\nfn add() {}\n\n\nfn bare() {}\n";

#[test]
fn docs_root_attaches_the_first_comment_sentence_per_symbol() {
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(dir.path().join("a.rs"), DOCUMENTED).unwrap();
    let storage = docs_storage("a.rs");

    let symbols = cards(&storage, "a.rs", Some(dir.path()), None);
    assert_eq!(symbols[0].symbol, "add");
    assert_eq!(symbols[0].doc, "Adds one.");
    assert_eq!(symbols[1].doc, "", "no comment above `bare`");

    let card = WiringCard {
        path: "a.rs".into(),
        symbols,
    };
    let text = render_cards(std::slice::from_ref(&card), None);
    assert!(
        text.contains("  add [function] L2-2  fn add()\n    Adds one.\n"),
        "{text}"
    );

    // The first thing a tight budget sheds is the doc summary.
    let signed_size = estimate_tokens(&card_lines(std::slice::from_ref(&card), true, false));
    let shed = render_cards(std::slice::from_ref(&card), Some(signed_size));
    assert!(!shed.contains("Adds one."), "{shed}");
    assert!(shed.contains("fn add()"), "{shed}");
}

#[test]
fn no_docs_root_means_no_file_is_read() {
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(dir.path().join("a.rs"), DOCUMENTED).unwrap();
    let storage = docs_storage("a.rs");
    assert!(
        cards(&storage, "a.rs", None, None)
            .iter()
            .all(|s| s.doc.is_empty())
    );
}

#[test]
fn a_missing_file_leaves_docs_empty() {
    let dir = tempfile::tempdir().unwrap();
    let storage = docs_storage("gone.rs");
    let symbols = cards(&storage, "gone.rs", Some(dir.path()), None);
    assert_eq!(symbols.len(), 2);
    assert!(symbols.iter().all(|s| s.doc.is_empty()));
}

#[test]
fn rbac_masked_symbols_never_carry_a_comment() {
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(dir.path().join("a.rs"), DOCUMENTED).unwrap();
    let storage = docs_storage("a.rs");
    let mask = |n: &Node| Node {
        path: "<rbac: hidden>".to_string(),
        symbol: "<rbac: hidden>".to_string(),
        ..n.clone()
    };
    let symbols = cards(&storage, "a.rs", Some(dir.path()), Some(&mask));
    assert_eq!(symbols.len(), 2);
    assert!(symbols.iter().all(|s| s.doc.is_empty()), "{symbols:?}");
}

#[test]
fn an_indexed_path_that_escapes_the_root_is_never_read() {
    let outer = tempfile::tempdir().unwrap();
    let root = outer.path().join("repo");
    std::fs::create_dir(&root).unwrap();
    std::fs::write(outer.path().join("outside.rs"), DOCUMENTED).unwrap();
    let storage = docs_storage("../outside.rs");
    let symbols = cards(&storage, "../outside.rs", Some(&root), None);
    assert!(symbols.iter().all(|s| s.doc.is_empty()), "{symbols:?}");
}

#[test]
fn one_hidden_symbol_bars_comments_for_every_symbol_in_its_file() {
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(dir.path().join("a.rs"), DOCUMENTED).unwrap();
    let storage = docs_storage("a.rs");
    let hide_bare = |n: &Node| {
        if n.symbol == "bare" {
            Node {
                path: "<rbac: hidden>".to_string(),
                symbol: "<rbac: hidden>".to_string(),
                ..n.clone()
            }
        } else {
            n.clone()
        }
    };
    let symbols = cards(&storage, "a.rs", Some(dir.path()), Some(&hide_bare));
    assert_eq!(symbols.len(), 2);
    assert!(
        symbols.iter().all(|s| s.doc.is_empty()),
        "visible `add` must not get a comment either: {symbols:?}"
    );
}
