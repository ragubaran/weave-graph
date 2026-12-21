use super::*;

#[test]
fn pull_asset_rejects_a_non_hex_checksum() {
    let dest = std::env::temp_dir().join("weave-vector-bge-test-reject.bin");
    let err = pull_asset("https://example.invalid/x", "not-hex", &dest).unwrap_err();
    assert!(err.contains("64-char hex digest"));
}

#[test]
fn pull_asset_rejects_a_short_checksum() {
    let dest = std::env::temp_dir().join("weave-vector-bge-test-short.bin");
    let err = pull_asset("https://example.invalid/x", "abcd", &dest).unwrap_err();
    assert!(err.contains("64-char hex digest"));
}

#[test]
fn bge_available_is_false_for_an_unknown_model_name() {
    assert!(!bge_available("not-a-real-model-xyz"));
}

#[test]
fn bge_model_dir_is_namespaced_by_model_name() {
    // Relies on the test process already having HOME or XDG_CACHE_HOME
    // set (true in any real shell, CI runner, or sandbox) rather than
    // mutating process-wide env vars, which would race other tests in
    // this binary running in parallel.
    let a = bge_model_dir("model-a").unwrap();
    let b = bge_model_dir("model-b").unwrap();
    assert_ne!(a, b);
    assert!(a.ends_with("bge/model-a"));
}

use std::collections::HashMap;

use weave_graph_core::embedding::EmbeddingError;

/// Stub provider for exercising `run_doctor`'s ranking/scoring logic
/// without a real model: one-hot vectors over the fixed corpus, so a
/// query's embedding is only ever similar to the exact corpus vector it
/// is told to point at (`overrides`, else its own `relevant_id`'s).
struct OneHotProvider {
    index: HashMap<&'static str, usize>,
    overrides: HashMap<&'static str, usize>,
}

impl OneHotProvider {
    fn new(overrides: HashMap<&'static str, usize>) -> Self {
        let index = CORPUS
            .iter()
            .enumerate()
            .map(|(i, (_, text))| (*text, i))
            .collect();
        Self { index, overrides }
    }

    fn vector_for(&self, i: usize) -> Vec<f32> {
        let mut v = vec![0.0; CORPUS.len()];
        v[i] = 1.0;
        v
    }
}

impl EmbeddingProvider for OneHotProvider {
    fn embed(&self, text: &str) -> Result<Vec<f32>, EmbeddingError> {
        let i = *self
            .index
            .get(text)
            .ok_or_else(|| EmbeddingError::Provider(format!("unknown corpus text: {text}")))?;
        Ok(self.vector_for(i))
    }

    fn embed_query(&self, text: &str) -> Result<Vec<f32>, EmbeddingError> {
        if let Some(&i) = self.overrides.get(text) {
            return Ok(self.vector_for(i));
        }
        let relevant_id = HELD_OUT
            .iter()
            .find(|q| q.query == text)
            .map(|q| q.relevant_id)
            .ok_or_else(|| EmbeddingError::Provider(format!("unknown query: {text}")))?;
        let (_, relevant_text) = CORPUS.iter().find(|(id, _)| *id == relevant_id).unwrap();
        self.embed(relevant_text)
    }

    fn dimensions(&self) -> usize {
        CORPUS.len()
    }

    fn model_id(&self) -> &str {
        "stub-one-hot"
    }
}

#[test]
fn run_doctor_passes_when_every_query_ranks_its_relevant_snippet_first() {
    let provider = OneHotProvider::new(HashMap::new());
    let outcome = run_doctor(&provider).unwrap();
    assert!(outcome.pass(), "{:?}", outcome.failures);
    assert_eq!(outcome.recall_at_k, 1.0);
    assert_eq!(outcome.ndcg_at_k, 1.0);
}

#[test]
fn run_doctor_reports_a_failure_when_a_query_misses_its_relevant_snippet() {
    // "image_resize" sits late in CORPUS; pointing its query at CORPUS[0]
    // instead gives every tied-at-zero entry before it (stable sort keeps
    // original order) a higher rank, pushing it past the top-K cutoff.
    let target = HELD_OUT
        .iter()
        .find(|q| q.relevant_id == "image_resize")
        .unwrap();
    assert_ne!(CORPUS[0].0, "image_resize");
    let mut overrides = HashMap::new();
    overrides.insert(target.query, 0usize);
    let outcome = run_doctor(&OneHotProvider::new(overrides)).unwrap();
    assert!(!outcome.pass());
    assert_eq!(outcome.failures.len(), 1);
    assert!(outcome.failures[0].contains("image_resize"));
    assert!(outcome.recall_at_k < 1.0);
}

#[test]
fn render_doctor_reports_targets_and_verdict() {
    let outcome = run_doctor(&OneHotProvider::new(HashMap::new())).unwrap();
    let report = render_doctor("stub-one-hot", &outcome);
    assert!(report.contains("Recall@"));
    assert!(report.contains("nDCG@"));
    assert!(report.ends_with("→ PASS"));
}

// ponytail: the fixed 10-snippet corpus has near-zero vocabulary overlap
// between unrelated topics, so even a non-semantic hash provider trivially
// separates them (recall@3=1.00, ndcg@3=0.938 measured) — this gate proves
// embeddings separate maximally-distinct topics, not genuine semantic
// understanding; a harder corpus (synonyms/paraphrases) would close that gap.
#[test]
fn mock_fnv_hash_embeddings_also_pass_the_held_out_gate() {
    let provider = weave_graph_core::embedding::MockEmbeddingProvider::new();
    let outcome = run_doctor(&provider).unwrap();
    assert!(outcome.pass());
}
