// 1. Standard library
use std::sync::OnceLock;

// 2. Third-party crates
use regex::Regex;
use tree_sitter::{Node, Parser};

/// One deterministic policy or safety violation detected on a source file.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AuditHit {
    pub check: &'static str,
    pub line: u32,
    pub message: String,
}

fn aws_key_re() -> Option<&'static Regex> {
    static RE: OnceLock<Option<Regex>> = OnceLock::new();
    RE.get_or_init(|| Regex::new(r"\bAKIA[0-9A-Z]{16}\b").ok())
        .as_ref()
}

fn pem_key_re() -> Option<&'static Regex> {
    static RE: OnceLock<Option<Regex>> = OnceLock::new();
    RE.get_or_init(|| Regex::new(r"-----BEGIN [A-Z0-9 ]*PRIVATE KEY-----").ok())
        .as_ref()
}

fn credential_assign_re() -> Option<&'static Regex> {
    static RE: OnceLock<Option<Regex>> = OnceLock::new();
    RE.get_or_init(|| {
        Regex::new(
            r#"(?i)\b(?:api[_-]?key|secret|token|password|passwd)\b\s*[:=]\s*["'][A-Za-z0-9_\-/+=]{32,}["']"#,
        )
        .ok()
    })
    .as_ref()
}

fn citation_re() -> Option<&'static Regex> {
    static RE: OnceLock<Option<Regex>> = OnceLock::new();
    RE.get_or_init(|| {
        Regex::new(r"docs?/[A-Za-z0-9_.-]+\.md|§|\bM\d+\.\d+\b|\b\d{4}-\d{2}-\d{2}\b").ok()
    })
    .as_ref()
}

fn allow_attr_re() -> Option<&'static Regex> {
    static RE: OnceLock<Option<Regex>> = OnceLock::new();
    RE.get_or_init(|| Regex::new(r"^#!?\[allow\(").ok())
        .as_ref()
}

/// Scans source text for fixed credential/secret patterns without logging matches.
pub fn scan_secret_patterns(source: &str) -> Vec<AuditHit> {
    let mut hits = Vec::new();
    for (idx, line) in source.lines().enumerate() {
        let line_no = (idx + 1) as u32;
        if aws_key_re().is_some_and(|re| re.is_match(line)) {
            hits.push(AuditHit {
                check: "secret_patterns",
                line: line_no,
                message: format!("line {line_no}: matched AWS access key pattern"),
            });
        }
        if pem_key_re().is_some_and(|re| re.is_match(line)) {
            hits.push(AuditHit {
                check: "secret_patterns",
                line: line_no,
                message: format!("line {line_no}: matched PEM private key header"),
            });
        }
        if credential_assign_re().is_some_and(|re| re.is_match(line)) {
            hits.push(AuditHit {
                check: "secret_patterns",
                line: line_no,
                message: format!("line {line_no}: matched high-risk credential literal"),
            });
        }
    }
    hits
}

fn is_rust_test_or_bench_path(path: &str) -> bool {
    let norm = path.replace('\\', "/");
    norm.starts_with("tests/")
        || norm.contains("/tests/")
        || norm.starts_with("benches/")
        || norm.contains("/benches/")
        || norm.starts_with("examples/")
        || norm.contains("/examples/")
        || norm.ends_with("/tests.rs")
        || norm == "tests.rs"
        || norm.ends_with("_test.rs")
}

/// Flags unguarded `unsafe` and panic/unwrap calls in non-test Rust source.
pub fn scan_rust_unsafe_surface(source: &str, path: &str) -> Vec<AuditHit> {
    if !path.ends_with(".rs") || is_rust_test_or_bench_path(path) {
        return Vec::new();
    }
    let Some(tree) = parse_rust_tree(source) else {
        return Vec::new();
    };
    let lines: Vec<&str> = source.lines().collect();
    let mut hits = Vec::new();
    walk_rust_unsafe(tree.root_node(), source.as_bytes(), &lines, &mut hits);
    hits
}

/// Flags `#[allow(...)]` attributes and doc/date citations in non-doc Rust comments.
pub fn scan_suppression_and_citations(source: &str, path: &str) -> Vec<AuditHit> {
    if !path.ends_with(".rs") || is_rust_test_or_bench_path(path) {
        return Vec::new();
    }
    let Some(tree) = parse_rust_tree(source) else {
        return Vec::new();
    };
    let mut hits = Vec::new();
    walk_rust_suppressions_and_citations(tree.root_node(), source.as_bytes(), &mut hits);
    hits
}

fn parse_rust_tree(source: &str) -> Option<tree_sitter::Tree> {
    let mut parser = Parser::new();
    parser
        .set_language(&tree_sitter_rust::LANGUAGE.into())
        .ok()?;
    parser.parse(source, None)
}

fn node_text<'a>(node: Node<'a>, src: &'a [u8]) -> &'a str {
    node.utf8_text(src).unwrap_or("")
}

fn has_preceding_safety_comment(node: Node, lines: &[&str]) -> bool {
    let start_row = node.start_position().row;
    let mut row = start_row;
    while row > 0 {
        row -= 1;
        let trimmed = lines.get(row).map_or("", |l| l.trim());
        if trimmed.is_empty() {
            continue;
        }
        return trimmed.starts_with("// Safety:") || trimmed.starts_with("/// Safety:");
    }
    false
}

fn is_cfg_test_attr(node: Node, src: &[u8]) -> bool {
    (node.kind() == "attribute_item" || node.kind() == "inner_attribute_item")
        && node_text(node, src).contains("cfg(test)")
}

fn walk_rust_unsafe(node: Node, src: &[u8], lines: &[&str], hits: &mut Vec<AuditHit>) {
    match node.kind() {
        "unsafe_block" => {
            if !has_preceding_safety_comment(node, lines) {
                let line = (node.start_position().row + 1) as u32;
                hits.push(AuditHit {
                    check: "unsafe_surface",
                    line,
                    message: format!(
                        "line {line}: unsafe block without preceding `// Safety:` comment"
                    ),
                });
            }
        }
        "function_item" => {
            let mut fc = node.walk();
            let is_unsafe = node
                .children(&mut fc)
                .any(|c| node_text(c, src) == "unsafe");
            if is_unsafe && !has_preceding_safety_comment(node, lines) {
                let line = (node.start_position().row + 1) as u32;
                hits.push(AuditHit {
                    check: "unsafe_surface",
                    line,
                    message: format!(
                        "line {line}: unsafe fn without preceding `// Safety:` comment"
                    ),
                });
            }
        }
        "call_expression" => {
            if let Some(func) = node.child_by_field_name("function")
                && func.kind() == "field_expression"
                && let Some(field) = func.child_by_field_name("field")
            {
                let name = node_text(field, src);
                if name == "unwrap" || name == "expect" {
                    let line = (node.start_position().row + 1) as u32;
                    hits.push(AuditHit {
                        check: "unsafe_surface",
                        line,
                        message: format!("line {line}: `{name}()` in non-test code"),
                    });
                }
            }
        }
        "macro_invocation" => {
            if let Some(mac) = node.child_by_field_name("macro") {
                let name = node_text(mac, src);
                if matches!(name, "panic" | "unreachable" | "todo" | "unimplemented") {
                    let line = (node.start_position().row + 1) as u32;
                    hits.push(AuditHit {
                        check: "unsafe_surface",
                        line,
                        message: format!("line {line}: `{name}!` macro in non-test code"),
                    });
                }
            }
        }
        _ => {}
    }

    let mut cursor = node.walk();
    let mut skip_next_cfg_test = false;
    for child in node.children(&mut cursor) {
        if is_cfg_test_attr(child, src) {
            skip_next_cfg_test = true;
            continue;
        }
        if skip_next_cfg_test && child.kind() != "line_comment" && child.kind() != "block_comment" {
            skip_next_cfg_test = false;
            continue;
        }
        walk_rust_unsafe(child, src, lines, hits);
    }
}

fn walk_rust_suppressions_and_citations(node: Node, src: &[u8], hits: &mut Vec<AuditHit>) {
    match node.kind() {
        "attribute_item" | "inner_attribute_item" => {
            let text = node_text(node, src).trim();
            if allow_attr_re().is_some_and(|re| re.is_match(text)) {
                let line = (node.start_position().row + 1) as u32;
                hits.push(AuditHit {
                    check: "suppression_and_citations",
                    line,
                    message: format!(
                        "line {line}: `#[allow(...)]` used instead of `#[expect(...)]`"
                    ),
                });
            }
        }
        "line_comment" | "block_comment" => {
            let text = node_text(node, src);
            if citation_re().is_some_and(|re| re.is_match(text)) {
                let line = (node.start_position().row + 1) as u32;
                hits.push(AuditHit {
                    check: "suppression_and_citations",
                    line,
                    message: format!(
                        "line {line}: comment cites external doc, section mark, milestone, or date"
                    ),
                });
            }
        }
        _ => {}
    }

    let mut cursor = node.walk();
    for child in node.children(&mut cursor) {
        walk_rust_suppressions_and_citations(child, src, hits);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn secret_scanner_catches_aws_pem_and_assignments_without_leaking_values() {
        let aws = ["AKIA", "IOSFODNN7EXAMPLE"].concat();
        let pem = ["-----BEGIN ", "RSA PRIVATE KEY-----"].concat();
        let tok = ["api_key = \"", "AbCdEfGhIjKlMnOpQrStUvWxYz0123456789", "\""].concat();
        let sample =
            format!("let k = \"{aws}\";\nlet p = \"{pem}\";\nlet {tok};\nlet ok = \"hello\";\n");
        let hits = scan_secret_patterns(&sample);
        assert_eq!(hits.len(), 3);
        assert!(hits.iter().all(|h| !h.message.contains("IOSFODNN7EXAMPLE")));
    }

    #[test]
    fn unsafe_surface_flags_missing_safety_and_unwraps_but_ignores_cfg_test() {
        let src = r#"
fn bad() {
    let x: Option<i32> = None;
    let _ = x.unwrap();
    unsafe { let _ = 1; }
}
fn ok() {
    // Safety: trivial test expression.
    unsafe { let _ = 1; }
}
#[cfg(test)]
mod tests {
    #[test]
    fn test_unwrap_allowed() {
        let _ = Some(1).unwrap();
    }
}
"#;
        let hits = scan_rust_unsafe_surface(src, "src/lib.rs");
        assert_eq!(hits.len(), 2, "{hits:?}");
        assert!(scan_rust_unsafe_surface(src, "src/tests.rs").is_empty());
    }

    #[test]
    fn suppression_and_citations_flags_allow_and_doc_dates() {
        let src = r#"
#[allow(dead_code)]
fn f() {}
// See docs/plan.md on 2026-10-10
fn g() {}
"#;
        let hits = scan_suppression_and_citations(src, "src/lib.rs");
        assert_eq!(hits.len(), 2, "{hits:?}");
    }
}
