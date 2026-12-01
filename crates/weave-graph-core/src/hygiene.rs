// 3. First-party workspace crates
use crate::model::{Node, NodeId};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum SquiggleKind {
    SwallowedError,
    DuplicateBlock,
    DeepNesting,
    SpecialCasing,
    NoisyComment,
    PoorNaming,
    DenseLine,
    CrampedLayout,
}

impl SquiggleKind {
    pub fn as_str(self) -> &'static str {
        match self {
            SquiggleKind::SwallowedError => "swallowed_error",
            SquiggleKind::DuplicateBlock => "duplicate_block",
            SquiggleKind::DeepNesting => "deep_nesting",
            SquiggleKind::SpecialCasing => "special_casing",
            SquiggleKind::NoisyComment => "noisy_comment",
            SquiggleKind::PoorNaming => "poor_naming",
            SquiggleKind::DenseLine => "dense_line",
            SquiggleKind::CrampedLayout => "cramped_layout",
        }
    }

    pub fn severity_weight(self, weights: &HygieneWeights) -> f32 {
        match self {
            SquiggleKind::SwallowedError => weights.swallowed_error,
            SquiggleKind::DuplicateBlock => weights.duplicate_block,
            SquiggleKind::DeepNesting => weights.deep_nesting,
            SquiggleKind::SpecialCasing => weights.special_casing,
            SquiggleKind::NoisyComment => weights.noisy_comment,
            SquiggleKind::PoorNaming => weights.poor_naming,
            SquiggleKind::DenseLine => weights.dense_line,
            SquiggleKind::CrampedLayout => weights.cramped_layout,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StyleArchetype {
    Minimal,
    Clean,
    Enterprise,
    Dense,
    Slop,
}

impl StyleArchetype {
    pub fn as_str(self) -> &'static str {
        match self {
            StyleArchetype::Minimal => "minimal",
            StyleArchetype::Clean => "clean",
            StyleArchetype::Enterprise => "enterprise",
            StyleArchetype::Dense => "dense",
            StyleArchetype::Slop => "slop",
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct HygieneSubscores {
    pub flatness: f32,
    pub naming: f32,
    pub simplicity: f32,
    pub comments: f32,
    pub error_handling: f32,
    pub layout: f32,
}

impl Default for HygieneSubscores {
    fn default() -> Self {
        Self {
            flatness: 1.0,
            naming: 1.0,
            simplicity: 1.0,
            comments: 1.0,
            error_handling: 1.0,
            layout: 1.0,
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct Squiggle {
    pub line: u32,
    pub col_start: u16,
    pub col_end: u16,
    pub probability: f32,
    pub kind: SquiggleKind,
    pub symbol_id: Option<NodeId>,
    pub symbol_name: Option<String>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct HygieneReport {
    pub path: String,
    pub score: f32,
    pub rl_hygiene: f32,
    pub subscores: HygieneSubscores,
    pub archetype: StyleArchetype,
    pub squiggles: Vec<Squiggle>,
}

/// Deterministic linear weights for hygiene sub-scores and RL penalty.
#[derive(Debug, Clone, PartialEq)]
pub struct HygieneWeights {
    pub swallowed_error: f32,
    pub duplicate_block: f32,
    pub deep_nesting: f32,
    pub special_casing: f32,
    pub noisy_comment: f32,
    pub poor_naming: f32,
    pub dense_line: f32,
    pub cramped_layout: f32,
    pub prior_lines: f32,
}

impl Default for HygieneWeights {
    fn default() -> Self {
        Self {
            swallowed_error: 0.58,
            duplicate_block: 0.58,
            deep_nesting: 0.42,
            special_casing: 0.34,
            noisy_comment: 0.16,
            poor_naming: 0.06,
            dense_line: 0.06,
            cramped_layout: 0.025,
            prior_lines: 16.0,
        }
    }
}

/// Pluggable hygiene analyzer interface.
pub trait HygieneAnalyzer {
    fn analyze_source(&self, path: &str, source: &str) -> HygieneReport;
}

/// Joins file-level squiggles to the innermost indexed AST symbol span.
pub fn attach_enclosing_symbols(report: &mut HygieneReport, nodes: &[Node]) {
    let file_nodes: Vec<&Node> = nodes.iter().filter(|n| n.path == report.path).collect();
    for sq in &mut report.squiggles {
        let best = file_nodes
            .iter()
            .copied()
            .filter(|n| n.line_start <= sq.line && sq.line <= n.line_end)
            .min_by_key(|n| n.line_end.saturating_sub(n.line_start));
        if let Some(node) = best {
            sq.symbol_id = Some(node.id);
            sq.symbol_name = Some(node.symbol.clone());
        }
    }
}

/// Computes Bayesian-shrunk document hygiene score, RL reward, and archetype.
pub fn score_from_subscores(
    subscores: &HygieneSubscores,
    weights: &HygieneWeights,
    squiggles: &[Squiggle],
    line_count: usize,
) -> (f32, f32, StyleArchetype) {
    let mean_sub = (subscores.flatness
        + subscores.naming
        + subscores.simplicity
        + subscores.comments
        + subscores.error_handling
        + subscores.layout)
        / 6.0;
    let penalty_sum: f32 = squiggles
        .iter()
        .map(|sq| sq.probability * sq.kind.severity_weight(weights))
        .sum();
    let denom = (line_count as f32).max(1.0) + weights.prior_lines;
    let rl_hygiene = (1.0 - (penalty_sum / denom) * 4.0).clamp(0.0, 1.0);
    let score = (0.65 * mean_sub + 0.35 * rl_hygiene).clamp(0.0, 1.0);

    let archetype = if score >= 0.92 && squiggles.is_empty() {
        StyleArchetype::Minimal
    } else if score >= 0.80 {
        StyleArchetype::Clean
    } else if subscores.naming < 0.70 {
        StyleArchetype::Enterprise
    } else if subscores.layout < 0.70 || subscores.flatness < 0.70 {
        StyleArchetype::Dense
    } else {
        StyleArchetype::Slop
    };
    (score, rl_hygiene, archetype)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn attach_enclosing_symbols_picks_innermost_node() {
        let nodes = vec![
            Node {
                id: 1,
                repo_id: "local".into(),
                path: "src/lib.rs".into(),
                symbol: "Outer".into(),
                kind: "struct".into(),
                line_start: 1,
                line_end: 30,
                signature: "struct Outer".into(),
            },
            Node {
                id: 2,
                repo_id: "local".into(),
                path: "src/lib.rs".into(),
                symbol: "Outer::inner".into(),
                kind: "method".into(),
                line_start: 10,
                line_end: 20,
                signature: "fn inner()".into(),
            },
        ];
        let mut report = HygieneReport {
            path: "src/lib.rs".into(),
            score: 0.75,
            rl_hygiene: 0.75,
            subscores: HygieneSubscores::default(),
            archetype: StyleArchetype::Clean,
            squiggles: vec![Squiggle {
                line: 14,
                col_start: 0,
                col_end: 10,
                probability: 0.8,
                kind: SquiggleKind::DeepNesting,
                symbol_id: None,
                symbol_name: None,
            }],
        };
        attach_enclosing_symbols(&mut report, &nodes);
        assert_eq!(report.squiggles[0].symbol_id, Some(2));
        assert_eq!(
            report.squiggles[0].symbol_name.as_deref(),
            Some("Outer::inner")
        );
    }

    #[test]
    fn score_from_subscores_classifies_minimal_and_slop() {
        let weights = HygieneWeights::default();
        let (s1, r1, a1) = score_from_subscores(&HygieneSubscores::default(), &weights, &[], 20);
        assert!(s1 > 0.99 && r1 > 0.99);
        assert_eq!(a1, StyleArchetype::Minimal);

        let noisy = vec![
            Squiggle {
                line: 3,
                col_start: 0,
                col_end: 20,
                probability: 0.95,
                kind: SquiggleKind::SwallowedError,
                symbol_id: None,
                symbol_name: None,
            };
            6
        ];
        let low = HygieneSubscores {
            error_handling: 0.3,
            comments: 0.4,
            ..HygieneSubscores::default()
        };
        let (s2, _, a2) = score_from_subscores(&low, &weights, &noisy, 15);
        assert!(s2 < 0.80, "expected < 0.80 for Slop, got {s2}");
        assert_eq!(a2, StyleArchetype::Slop);
    }
}
