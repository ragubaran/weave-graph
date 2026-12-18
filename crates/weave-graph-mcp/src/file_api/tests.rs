use super::*;
use crate::tools::FileApiArgs;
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
            })
            .collect(),
    };

    // No budget: every span plus its signature.
    let full = render_cards(std::slice::from_ref(&card), None);
    assert!(full.contains("  fn_symbol_00 [function] L1-2  fn fn_symbol_0(a: u32"));

    // Comfortable budget keeps the full cards.
    let roomy = render_cards(std::slice::from_ref(&card), Some(1000));
    assert_eq!(full, roomy);

    // Middle budget drops signatures but keeps every span.
    let spans = render_cards(std::slice::from_ref(&card), Some(100));
    assert!(
        spans.contains("  fn_symbol_29 [function] L1-2\n"),
        "{spans}"
    );
    assert!(!spans.contains("(a: u32"), "signatures shed: {spans}");

    // Tight budget sheds to per-file symbol names.
    let shed = render_cards(std::slice::from_ref(&card), Some(35));
    assert!(shed.contains("big.rs: "), "{shed}");
    assert!(!shed.contains("[function]"), "card detail shed: {shed}");
    assert!(crate::tools::estimate_tokens(&shed) <= 35, "{shed}");

    // Still over → per-file counts.
    let counts = render_cards(std::slice::from_ref(&card), Some(8));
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
