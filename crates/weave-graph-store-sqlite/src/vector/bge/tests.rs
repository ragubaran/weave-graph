use std::path::Path;

use weave_graph_core::embedding::EmbeddingError;

use super::BgeEmbeddingProvider;

// Full load-and-embed correctness (tokenizer + safetensors forward pass)
// needs the real `BAAI/bge-small-en-v1.5` assets, which this crate never
// fetches (see module docs). These tests cover every error path that is
// reachable without them; the forward-pass itself is left to be verified
// once real model files are available locally, not simulated here.

#[test]
fn load_reports_a_missing_config_file() {
    let missing = Path::new("/nonexistent/bge/config.json");
    let err = BgeEmbeddingProvider::load(missing, missing, missing).unwrap_err();
    match err {
        EmbeddingError::Provider(msg) => assert!(msg.contains("config.json")),
        other => panic!("expected Provider error, got {other:?}"),
    }
}

#[test]
fn load_reports_a_malformed_config_file() {
    let dir = tempfile::tempdir().unwrap();
    let config_path = dir.path().join("config.json");
    std::fs::write(&config_path, b"not json").unwrap();
    let missing = Path::new("/nonexistent/bge/tokenizer.json");
    let err = BgeEmbeddingProvider::load(&config_path, missing, missing).unwrap_err();
    match err {
        EmbeddingError::Provider(msg) => assert!(msg.contains("config.json")),
        other => panic!("expected Provider error, got {other:?}"),
    }
}

#[test]
fn load_reports_a_config_missing_required_fields() {
    let dir = tempfile::tempdir().unwrap();
    let config_path = dir.path().join("config.json");
    std::fs::write(&config_path, b"{}").unwrap();
    let missing = Path::new("/nonexistent/bge/tokenizer.json");
    let err = BgeEmbeddingProvider::load(&config_path, missing, missing).unwrap_err();
    assert!(matches!(err, EmbeddingError::Provider(_)));
}

#[test]
#[ignore = "needs real bge-small-en-v1.5 assets; set WEAVE_BGE_DIR to a dir \
            holding config.json/tokenizer.json/model.safetensors"]
fn load_and_embed_runs_a_real_forward_pass() {
    use weave_graph_core::embedding::EmbeddingProvider;

    let dir = std::env::var("WEAVE_BGE_DIR").expect("WEAVE_BGE_DIR not set");
    let dir = Path::new(&dir);
    let provider = BgeEmbeddingProvider::load(
        &dir.join("config.json"),
        &dir.join("tokenizer.json"),
        &dir.join("model.safetensors"),
    )
    .unwrap();
    assert_eq!(provider.dimensions(), 384);

    let a = provider
        .embed("fn authenticate_user(token: &str) -> bool")
        .unwrap();
    let b = provider
        .embed("fn verify_jwt_session(token: &str) -> bool")
        .unwrap();
    let c = provider
        .embed("fn render_invoice_pdf(order: &Order) -> Vec<u8>")
        .unwrap();
    assert_eq!(a.len(), 384);
    let norm: f32 = a.iter().map(|x| x * x).sum::<f32>().sqrt();
    assert!(
        (norm - 1.0).abs() < 1e-3,
        "expected L2-normalized, got {norm}"
    );

    let cosine = |x: &[f32], y: &[f32]| -> f32 { x.iter().zip(y).map(|(p, q)| p * q).sum() };
    // Two auth-related functions must sit closer together than either does
    // to an unrelated one: the one correctness signal a forward pass with
    // real weights (vs. random/garbage weights) actually gives us.
    assert!(cosine(&a, &b) > cosine(&a, &c));
}
