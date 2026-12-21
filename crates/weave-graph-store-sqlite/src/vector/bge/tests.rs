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
