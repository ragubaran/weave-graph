// 1. Standard library
use std::collections::HashSet;
use std::path::Path;

// 2. Third-party crates
use tree_sitter::{Node, Parser, Tree};

// 3. First-party workspace crates
use crate::language::Language;
use weave_graph_core::hygiene::{
    HygieneAnalyzer, HygieneReport, HygieneSubscores, HygieneWeights, Squiggle, SquiggleKind,
    score_from_subscores,
};

const MAX_REL_DIST: usize = 32;
const MIN_DUP_DIST: usize = 8;

/// Pluggable AST + SimHash hygiene analyzer using `weave-graph-parse` grammars.
#[derive(Debug, Clone, Default)]
pub struct AstHygieneAnalyzer {
    pub weights: HygieneWeights,
}

impl AstHygieneAnalyzer {
    pub fn new(weights: HygieneWeights) -> Self {
        Self { weights }
    }
}

impl HygieneAnalyzer for AstHygieneAnalyzer {
    fn analyze_source(&self, path: &str, source: &str) -> HygieneReport {
        let lines: Vec<&str> = source.lines().collect();
        let line_count = lines.len();
        let mut squiggles = Vec::new();

        if let Some(tree) = parse_tree_for_path(path, source) {
            walk_ast_hygiene(
                tree.root_node(),
                source.as_bytes(),
                &lines,
                0,
                &mut squiggles,
            );
        }
        scan_line_hygiene(&lines, &mut squiggles);
        scan_simhash_duplicates(&lines, &mut squiggles);

        squiggles.sort_by_key(|s| (s.line, s.col_start));
        squiggles.dedup_by(|a, b| a.line == b.line && a.kind == b.kind);

        let subscores = compute_subscores(&squiggles, line_count);
        let (score, rl_hygiene, archetype) =
            score_from_subscores(&subscores, &self.weights, &squiggles, line_count);

        HygieneReport {
            path: path.to_string(),
            score,
            rl_hygiene,
            subscores,
            archetype,
            squiggles,
        }
    }
}

fn parse_tree_for_path(path: &str, source: &str) -> Option<Tree> {
    let language = Language::from_path(Path::new(path))?;
    let mut parser = Parser::new();
    parser.set_language(&language.grammar()).ok()?;
    parser.parse(source, None)
}

fn node_text<'a>(node: Node<'a>, src: &'a [u8]) -> &'a str {
    node.utf8_text(src).unwrap_or("")
}

fn push_squiggle(
    squiggles: &mut Vec<Squiggle>,
    line: u32,
    col_start: u16,
    col_end: u16,
    probability: f32,
    kind: SquiggleKind,
) {
    squiggles.push(Squiggle {
        line,
        col_start,
        col_end,
        probability: probability.clamp(0.0, 1.0),
        kind,
        symbol_id: None,
        symbol_name: None,
    });
}

fn is_control_flow_kind(kind: &str) -> bool {
    matches!(
        kind,
        "if_statement"
            | "if_expression"
            | "for_statement"
            | "for_expression"
            | "while_statement"
            | "while_expression"
            | "match_expression"
            | "loop_expression"
            | "try_statement"
            | "switch_statement"
    )
}

fn walk_ast_hygiene(
    node: Node,
    src: &[u8],
    lines: &[&str],
    depth: usize,
    squiggles: &mut Vec<Squiggle>,
) {
    let kind = node.kind();
    let next_depth = if is_control_flow_kind(kind) {
        let d = depth + 1;
        if d >= 4 {
            let pos = node.start_position();
            let line = (pos.row + 1) as u32;
            let prob = (0.55 + 0.10 * ((d - 4) as f32)).min(0.95);
            push_squiggle(
                squiggles,
                line,
                pos.column as u16,
                (pos.column + 16) as u16,
                prob,
                SquiggleKind::DeepNesting,
            );
        }
        d
    } else {
        depth
    };

    if kind == "catch_clause" || kind == "except_clause" {
        check_swallowed_handler(node, src, squiggles);
    } else if kind == "if_statement" || kind == "if_expression" {
        check_special_casing_chain(node, squiggles);
    } else if kind == "line_comment" || kind == "block_comment" || kind == "comment" {
        check_comment_noise(node, src, lines, squiggles);
    } else if kind == "identifier" || kind == "field_identifier" || kind == "type_identifier" {
        check_identifier_naming(node, src, squiggles);
    }

    let mut cursor = node.walk();
    for child in node.children(&mut cursor) {
        walk_ast_hygiene(child, src, lines, next_depth, squiggles);
    }
}

fn check_swallowed_handler(node: Node, src: &[u8], squiggles: &mut Vec<Squiggle>) {
    let body_text = node_text(node, src).trim();
    let compact: String = body_text.chars().filter(|c| !c.is_whitespace()).collect();
    let is_empty_catch = compact.ends_with("{}")
        || compact.contains(":pass")
        || compact.contains(":returnNone")
        || compact.ends_with("pass");
    if is_empty_catch {
        let pos = node.start_position();
        push_squiggle(
            squiggles,
            (pos.row + 1) as u32,
            pos.column as u16,
            (pos.column + 12) as u16,
            0.88,
            SquiggleKind::SwallowedError,
        );
    }
}

fn check_special_casing_chain(node: Node, squiggles: &mut Vec<Squiggle>) {
    // Only score from the head `if`, not nested `else if` children.
    if node
        .parent()
        .is_some_and(|p| p.kind() == "else_clause" || p.kind() == "elif_clause")
    {
        return;
    }
    let mut branches = 1usize;
    let mut cur = node;
    while let Some(alt) = cur.child_by_field_name("alternative") {
        branches += 1;
        if (alt.kind() == "else_clause" || alt.kind() == "elif_clause")
            && let Some(inner) = alt.named_child(0)
            && (inner.kind() == "if_statement" || inner.kind() == "if_expression")
        {
            cur = inner;
            continue;
        }
        break;
    }
    if branches >= 4 {
        let pos = node.start_position();
        let prob = (0.60 + 0.08 * ((branches - 4) as f32)).min(0.95);
        push_squiggle(
            squiggles,
            (pos.row + 1) as u32,
            pos.column as u16,
            (pos.column + 12) as u16,
            prob,
            SquiggleKind::SpecialCasing,
        );
    }
}

fn check_comment_noise(node: Node, src: &[u8], lines: &[&str], squiggles: &mut Vec<Squiggle>) {
    let raw = node_text(node, src).trim();
    let pos = node.start_position();
    let line = (pos.row + 1) as u32;

    if raw.contains("# noqa") || raw.contains("@ts-ignore") || raw.contains("@ts-expect-error") {
        push_squiggle(
            squiggles,
            line,
            pos.column as u16,
            (pos.column + raw.len().min(32)) as u16,
            0.78,
            SquiggleKind::SwallowedError,
        );
        return;
    }

    let stripped = raw
        .trim_start_matches('/')
        .trim_start_matches('#')
        .trim_start_matches('*')
        .trim();
    if stripped.starts_with("Step ") || stripped.starts_with("...") || stripped.contains("TODO") {
        push_squiggle(
            squiggles,
            line,
            pos.column as u16,
            (pos.column + raw.len().min(32)) as u16,
            0.68,
            SquiggleKind::NoisyComment,
        );
        return;
    }

    if let Some(next_line) = lines.get(pos.row + 1) {
        let c_tokens = ident_tokens(stripped);
        let n_tokens = ident_tokens(next_line);
        if c_tokens.len() >= 2 && !n_tokens.is_empty() {
            let overlap = c_tokens.intersection(&n_tokens).count();
            if overlap * 5 >= c_tokens.len() * 3 {
                push_squiggle(
                    squiggles,
                    line,
                    pos.column as u16,
                    (pos.column + raw.len().min(32)) as u16,
                    0.65,
                    SquiggleKind::NoisyComment,
                );
            }
        }
    }
}

fn check_identifier_naming(node: Node, src: &[u8], squiggles: &mut Vec<Squiggle>) {
    let name = node_text(node, src);
    let pos = node.start_position();
    let line = (pos.row + 1) as u32;
    let is_ceremony = name.len() > 10
        && (name.ends_with("Factory")
            || name.ends_with("Manager")
            || name.ends_with("Helper")
            || name.ends_with("Handler"));
    let is_dead_suffix = name.ends_with("_old") || name.ends_with("_bak") || name.ends_with("_tmp");
    if is_ceremony || is_dead_suffix {
        push_squiggle(
            squiggles,
            line,
            pos.column as u16,
            (pos.column + name.len()) as u16,
            0.62,
            SquiggleKind::PoorNaming,
        );
    }
}

fn scan_line_hygiene(lines: &[&str], squiggles: &mut Vec<Squiggle>) {
    let mut consecutive_non_blank = 0usize;
    for (idx, line) in lines.iter().enumerate() {
        let line_no = (idx + 1) as u32;
        let trimmed = line.trim();
        if trimmed.is_empty() {
            consecutive_non_blank = 0;
            continue;
        }
        consecutive_non_blank += 1;
        if consecutive_non_blank == 25 {
            push_squiggle(
                squiggles,
                line_no,
                0,
                trimmed.len().min(40) as u16,
                0.62,
                SquiggleKind::CrampedLayout,
            );
        }
        let chain_dots = trimmed.matches(").").count();
        if line.len() > 100 || chain_dots >= 3 {
            push_squiggle(
                squiggles,
                line_no,
                0,
                line.len().min(120) as u16,
                0.70,
                SquiggleKind::DenseLine,
            );
        }
    }
}

fn scan_simhash_duplicates(lines: &[&str], squiggles: &mut Vec<Squiggle>) {
    if lines.len() < MIN_DUP_DIST + 4 {
        return;
    }
    let window = 4usize;
    let mut hashes: Vec<(u32, u64)> = Vec::with_capacity(lines.len());
    for start in 0..=lines.len().saturating_sub(window) {
        let slice = &lines[start..start + window];
        let non_trivial = slice.iter().filter(|l| l.trim().len() >= 10).count();
        if non_trivial < 3 {
            continue;
        }
        let h = simhash_window(slice);
        hashes.push(((start + 1) as u32, h));
    }

    for i in 0..hashes.len() {
        let (line_a, h_a) = hashes[i];
        for &(line_b, h_b) in hashes.iter().skip(i + 1) {
            let dist_lines = (line_b - line_a) as usize;
            if dist_lines < MIN_DUP_DIST {
                continue;
            }
            if dist_lines > MAX_REL_DIST {
                break;
            }
            if (h_a ^ h_b).count_ones() <= 3 {
                push_squiggle(squiggles, line_b, 0, 24, 0.78, SquiggleKind::DuplicateBlock);
                break;
            }
        }
    }
}

fn simhash_window(lines: &[&str]) -> u64 {
    let mut acc = [0i32; 40];
    for line in lines {
        for tok in skeleton_tokens(line) {
            let h = fnv1a_64(tok.as_bytes());
            for (bit, slot) in acc.iter_mut().enumerate() {
                if (h >> bit) & 1 == 1 {
                    *slot += 1;
                } else {
                    *slot -= 1;
                }
            }
        }
    }
    let mut out = 0u64;
    for (bit, &val) in acc.iter().enumerate() {
        if val > 0 {
            out |= 1u64 << bit;
        }
    }
    out
}

fn skeleton_tokens(line: &str) -> Vec<String> {
    let mut tokens = Vec::new();
    let mut cur = String::new();
    for ch in line.chars() {
        if ch.is_ascii_alphanumeric() || ch == '_' {
            cur.push(ch);
        } else {
            if !cur.is_empty() {
                let normalized = if matches!(
                    cur.as_str(),
                    "fn" | "let" | "if" | "else" | "for" | "while" | "return" | "def" | "const"
                ) {
                    cur.clone()
                } else {
                    "ID".to_string()
                };
                tokens.push(normalized);
                cur.clear();
            }
            if !ch.is_whitespace() {
                tokens.push(ch.to_string());
            }
        }
    }
    if !cur.is_empty() {
        tokens.push(cur);
    }
    tokens
}

fn fnv1a_64(bytes: &[u8]) -> u64 {
    let mut h = 0xcbf2_9ce4_8422_2325u64;
    for &b in bytes {
        h ^= u64::from(b);
        h = h.wrapping_mul(0x0100_0000_01b3);
    }
    h
}

fn ident_tokens(text: &str) -> HashSet<String> {
    text.split(|c: char| !c.is_ascii_alphanumeric() && c != '_')
        .filter(|w| w.len() >= 3)
        .map(|w| w.to_ascii_lowercase())
        .collect()
}

fn compute_subscores(squiggles: &[Squiggle], line_count: usize) -> HygieneSubscores {
    let norm = (line_count as f32).max(12.0);
    let count_penalty = |match_fn: fn(SquiggleKind) -> bool, weight: f32| -> f32 {
        let hits: f32 = squiggles
            .iter()
            .filter(|s| match_fn(s.kind))
            .map(|s| s.probability)
            .sum();
        (1.0 - (hits * weight) / (norm / 12.0)).clamp(0.0, 1.0)
    };
    HygieneSubscores {
        flatness: count_penalty(|k| k == SquiggleKind::DeepNesting, 0.30),
        naming: count_penalty(|k| k == SquiggleKind::PoorNaming, 0.25),
        simplicity: count_penalty(
            |k| {
                matches!(
                    k,
                    SquiggleKind::SpecialCasing | SquiggleKind::DuplicateBlock
                )
            },
            0.35,
        ),
        comments: count_penalty(|k| k == SquiggleKind::NoisyComment, 0.25),
        error_handling: count_penalty(|k| k == SquiggleKind::SwallowedError, 0.45),
        layout: count_penalty(
            |k| matches!(k, SquiggleKind::DenseLine | SquiggleKind::CrampedLayout),
            0.20,
        ),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn clean_rust_code_scores_minimal_with_no_squiggles() {
        let analyzer = AstHygieneAnalyzer::default();
        let src = "pub fn add(a: i32, b: i32) -> i32 {\n    a + b\n}\n";
        let report = analyzer.analyze_source("src/math.rs", src);
        assert!(report.squiggles.is_empty(), "{:?}", report.squiggles);
        assert!(report.score > 0.95);
    }

    #[test]
    fn detects_deep_nesting_swallowed_catch_and_noisy_comments() {
        let analyzer = AstHygieneAnalyzer::default();
        let ts_src = r#"
function processData(items: number[]) {
    // Step 1: iterate items
    try {
        if (items.length > 0) {
            for (const x of items) {
                if (x > 10) {
                    if (x < 100) {
                        console.log(x);
                    }
                }
            }
        }
    } catch (e) {}
}
"#;
        let report = analyzer.analyze_source("src/app.ts", ts_src);
        assert!(
            report
                .squiggles
                .iter()
                .any(|s| s.kind == SquiggleKind::DeepNesting),
            "{:?}",
            report.squiggles
        );
        assert!(
            report
                .squiggles
                .iter()
                .any(|s| s.kind == SquiggleKind::SwallowedError),
            "{:?}",
            report.squiggles
        );
        assert!(
            report
                .squiggles
                .iter()
                .any(|s| s.kind == SquiggleKind::NoisyComment),
            "{:?}",
            report.squiggles
        );
    }

    #[test]
    fn detects_simhash_duplicate_blocks_across_renamed_variables() {
        let analyzer = AstHygieneAnalyzer::default();
        let src = r#"
fn alpha(a: i32, b: i32) -> i32 {
    let x = a + 10;
    let y = b * 2;
    let z = x + y;
    z
}

fn spacer() -> i32 {
    42
}

fn beta(m: i32, n: i32) -> i32 {
    let p = m + 10;
    let q = n * 2;
    let r = p + q;
    r
}
"#;
        let report = analyzer.analyze_source("src/dup.rs", src);
        assert!(
            report
                .squiggles
                .iter()
                .any(|s| s.kind == SquiggleKind::DuplicateBlock),
            "{:?}",
            report.squiggles
        );
    }
}
