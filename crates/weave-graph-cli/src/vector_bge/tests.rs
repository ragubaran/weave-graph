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
