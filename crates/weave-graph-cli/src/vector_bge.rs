//! `vector-bge` feature: downloads and verifies the three local files
//! `BgeEmbeddingProvider` needs (`config.json`, `tokenizer.json`,
//! `model.safetensors`), mirroring `slm.rs`'s `pull_model` discipline —
//! no auto-fetch, and no hardcoded "known good" checksum baked into this
//! binary: the caller supplies the publisher's sha256 for every file.

use std::path::{Path, PathBuf};
use std::process::Command;

use weave_graph_core::embedding::EmbeddingProvider;

pub(crate) const BGE_SMALL_EN_V1_5: &str = "bge-small-en-v1.5";

pub(crate) struct BgeAsset {
    pub(crate) file_name: &'static str,
    pub(crate) url: &'static str,
}

pub(crate) const BGE_SMALL_EN_V1_5_ASSETS: [BgeAsset; 3] = [
    BgeAsset {
        file_name: "config.json",
        url: "https://huggingface.co/BAAI/bge-small-en-v1.5/resolve/main/config.json",
    },
    BgeAsset {
        file_name: "tokenizer.json",
        url: "https://huggingface.co/BAAI/bge-small-en-v1.5/resolve/main/tokenizer.json",
    },
    BgeAsset {
        file_name: "model.safetensors",
        url: "https://huggingface.co/BAAI/bge-small-en-v1.5/resolve/main/model.safetensors",
    },
];

/// `$XDG_CACHE_HOME/weave/bge/<model>/`. Never falls back to the
/// world-writable shared temp directory: with no per-user cache root
/// resolvable, pulling a model is refused outright rather than writing
/// into `/tmp`, where another local user could plant a symlink at the
/// predictable path first.
pub(crate) fn bge_model_dir(model_name: &str) -> Result<PathBuf, String> {
    let base = std::env::var("XDG_CACHE_HOME")
        .map(PathBuf::from)
        .or_else(|_| std::env::var("HOME").map(|h| PathBuf::from(h).join(".cache")))
        .map_err(|_| {
            "cannot resolve a per-user cache directory: set XDG_CACHE_HOME or HOME".to_string()
        })?;
    Ok(base.join("weave").join("bge").join(model_name))
}

/// Same digest as `slm::sha256_file`, duplicated rather than shared: that
/// function lives behind `#[cfg(feature = "slm")]`, and `vector-bge` must
/// not implicitly require the `slm` feature too (Core Invariant 8, feature
/// isolation).
fn sha256_file(path: &Path) -> Result<String, String> {
    use sha2::{Digest, Sha256};
    let bytes = std::fs::read(path).map_err(|e| format!("{}: {e}", path.display()))?;
    let mut hasher = Sha256::new();
    hasher.update(&bytes);
    Ok(format!("{:x}", hasher.finalize()))
}

pub(crate) fn bge_available(model_name: &str) -> bool {
    let Ok(dir) = bge_model_dir(model_name) else {
        return false;
    };
    BGE_SMALL_EN_V1_5_ASSETS.iter().all(|asset| {
        let path = dir.join(asset.file_name);
        path.is_file()
            && std::fs::metadata(&path)
                .map(|m| m.len() > 0)
                .unwrap_or(false)
    })
}

/// Downloads one asset via `curl` (the one subprocess use for network
/// I/O — no HTTP client is linked into any crate, same as
/// `slm::pull_model`) into an unpredictable, securely-created temp file in
/// `dest`'s own directory (so the final rename stays on one filesystem and
/// is atomic), verifies the caller's expected sha256, then persists it.
/// Never writes through a predictable path another process could symlink
/// ahead of us — `tempfile` creates with a random name and restrictive
/// permissions, unlike a fixed `<dest>.part`.
pub(crate) fn pull_asset(url: &str, expected_sha256: &str, dest: &Path) -> Result<(), String> {
    if expected_sha256.len() != 64 || !expected_sha256.chars().all(|c| c.is_ascii_hexdigit()) {
        return Err(format!(
            "--sha256 must be a 64-char hex digest, got {expected_sha256}"
        ));
    }
    let dir = dest
        .parent()
        .ok_or_else(|| format!("{} has no parent directory", dest.display()))?;
    crate::fs_safety::ensure_private_dir(dir)?;
    let temp = tempfile::Builder::new()
        .prefix(".weave-bge-")
        .tempfile_in(dir)
        .map_err(|e| format!("creating a temp file in {}: {e}", dir.display()))?;
    let output = Command::new("curl")
        .args(["-fL", "--retry", "3", "-o"])
        .arg(temp.path())
        .arg(url)
        .output()
        .map_err(|e| format!("curl spawn failed (is curl installed?): {e}"))?;
    if !output.status.success() {
        return Err(format!(
            "download failed ({}): {}",
            output.status,
            String::from_utf8_lossy(&output.stderr).trim()
        ));
    }
    let actual = sha256_file(temp.path())?;
    if actual != expected_sha256.to_lowercase() {
        return Err(format!(
            "checksum mismatch: expected {expected_sha256}, downloaded {actual} — file removed"
        ));
    }
    temp.persist(dest)
        .map_err(|e| format!("installing to {}: {e}", dest.display()))?;
    Ok(())
}

/// Pulls all three `bge-small-en-v1.5` assets, each against its own
/// explicit checksum. Stops at the first failure — a partially pulled
/// model directory is never treated as available (`bge_available`
/// checks every file).
pub(crate) fn pull_bge_small_en_v1_5(
    sha256_config: &str,
    sha256_tokenizer: &str,
    sha256_model: &str,
) -> Result<PathBuf, String> {
    let dir = bge_model_dir(BGE_SMALL_EN_V1_5)?;
    let shas = [sha256_config, sha256_tokenizer, sha256_model];
    for (asset, sha) in BGE_SMALL_EN_V1_5_ASSETS.iter().zip(shas) {
        pull_asset(asset.url, sha, &dir.join(asset.file_name))?;
    }
    Ok(dir)
}

/// One held-out query: a natural-language question plus the one corpus
/// snippet id it should retrieve above every distractor.
pub(crate) struct HeldOutQuery {
    pub(crate) query: &'static str,
    pub(crate) relevant_id: &'static str,
}

/// Small, fixed code corpus (id, snippet) the held-out queries are ranked
/// against. Synthetic rather than this repo's own source — a fixed corpus
/// keeps the gate's pass/fail stable across refactors, mirroring
/// `slm::HELD_OUT`'s own synthetic symbol tables.
pub(crate) const CORPUS: [(&str, &str); 10] = [
    (
        "auth_login",
        "fn login(username: &str, password: &str) -> Result<Session, AuthError> { verify_credentials(username, password)?; create_session(username) }",
    ),
    (
        "auth_jwt",
        "fn verify_jwt(token: &str, secret: &[u8]) -> Result<Claims, JwtError> { decode_and_validate(token, secret) }",
    ),
    (
        "pdf_render",
        "fn render_invoice_pdf(order: &Order) -> Vec<u8> { let mut doc = PdfDocument::new(); doc.add_page(order.to_layout()); doc.finish() }",
    ),
    (
        "csv_export",
        "fn export_rows_to_csv(rows: &[Row], path: &Path) -> io::Result<()> { let mut writer = csv::Writer::from_path(path)?; for row in rows { writer.serialize(row)?; } Ok(()) }",
    ),
    (
        "http_retry",
        "fn fetch_with_retry(url: &str, max_attempts: u32) -> Result<Response, HttpError> { for _ in 0..max_attempts { if let Ok(r) = http_get(url) { return Ok(r); } } Err(HttpError::Exhausted) }",
    ),
    (
        "cache_lru",
        "struct LruCache<K, V> { map: HashMap<K, V>, order: VecDeque<K>, capacity: usize }",
    ),
    (
        "graph_bfs",
        "fn breadth_first_search(graph: &Graph, start: NodeId) -> Vec<NodeId> { let mut queue = VecDeque::from([start]); let mut visited = HashSet::new(); visited.insert(start); while let Some(n) = queue.pop_front() { for next in graph.neighbors(n) { if visited.insert(next) { queue.push_back(next); } } } visited.into_iter().collect() }",
    ),
    (
        "sql_migration",
        "fn apply_migration(conn: &Connection, migration: &Migration) -> Result<(), MigrationError> { conn.execute_batch(&migration.sql) }",
    ),
    (
        "image_resize",
        "fn resize_thumbnail(image: &DynamicImage, width: u32, height: u32) -> DynamicImage { image.resize(width, height, FilterType::Lanczos3) }",
    ),
    (
        "rate_limiter",
        "fn allow_request(bucket: &mut TokenBucket, now: Instant) -> bool { bucket.refill(now); bucket.try_consume(1) }",
    ),
];

pub(crate) const HELD_OUT: [HeldOutQuery; 6] = [
    HeldOutQuery {
        query: "who logs a user in with a password",
        relevant_id: "auth_login",
    },
    HeldOutQuery {
        query: "check a JSON web token signature",
        relevant_id: "auth_jwt",
    },
    HeldOutQuery {
        query: "generate a PDF for an invoice",
        relevant_id: "pdf_render",
    },
    HeldOutQuery {
        query: "write table rows out as CSV",
        relevant_id: "csv_export",
    },
    HeldOutQuery {
        query: "retry an HTTP request on failure",
        relevant_id: "http_retry",
    },
    HeldOutQuery {
        query: "shrink an image to a thumbnail",
        relevant_id: "image_resize",
    },
];

/// Top-k cutoff for both Recall@k and nDCG@k.
const K: usize = 3;

fn cosine(a: &[f32], b: &[f32]) -> f32 {
    let dot: f32 = a.iter().zip(b).map(|(x, y)| x * y).sum();
    let norm_a: f32 = a.iter().map(|x| x * x).sum::<f32>().sqrt();
    let norm_b: f32 = b.iter().map(|x| x * x).sum::<f32>().sqrt();
    if norm_a == 0.0 || norm_b == 0.0 {
        0.0
    } else {
        dot / (norm_a * norm_b)
    }
}

pub(crate) struct DoctorOutcome {
    pub(crate) recall_at_k: f64,
    pub(crate) ndcg_at_k: f64,
    pub(crate) failures: Vec<String>,
}

impl DoctorOutcome {
    /// Requires every held-out query to retrieve its relevant snippet
    /// within the top `K`: the quality bar Phase 8's hold note requires
    /// before neural semantic search can be a production claim.
    pub(crate) fn pass(&self) -> bool {
        self.failures.is_empty()
    }
}

/// Embeds the fixed corpus once, then ranks it by cosine similarity
/// against each held-out query's embedding. Binary relevance (exactly one
/// relevant snippet per query) makes the ideal DCG always `1.0`, so
/// nDCG@k reduces to `1 / log2(rank + 2)` when the hit lands in the top
/// `K`, and `0` otherwise.
pub(crate) fn run_doctor(provider: &dyn EmbeddingProvider) -> Result<DoctorOutcome, String> {
    let corpus_vecs: Vec<(&str, Vec<f32>)> = CORPUS
        .iter()
        .map(|(id, text)| {
            provider
                .embed(text)
                .map(|v| (*id, v))
                .map_err(|e| e.to_string())
        })
        .collect::<Result<_, _>>()?;

    let mut hits = 0usize;
    let mut ndcg_sum = 0.0;
    let mut failures = Vec::new();
    for q in HELD_OUT.iter() {
        let qvec = provider.embed_query(q.query).map_err(|e| e.to_string())?;
        let mut ranked: Vec<(&str, f32)> = corpus_vecs
            .iter()
            .map(|(id, v)| (*id, cosine(&qvec, v)))
            .collect();
        ranked.sort_by(|a, b| b.1.partial_cmp(&a.1).unwrap_or(std::cmp::Ordering::Equal));
        let rank = ranked.iter().position(|(id, _)| *id == q.relevant_id);
        match rank {
            Some(r) if r < K => {
                hits += 1;
                ndcg_sum += 1.0 / (r as f64 + 2.0).log2();
            }
            _ => failures.push(format!("{:?}: {} not in top {K}", q.query, q.relevant_id)),
        }
    }
    let total = HELD_OUT.len() as f64;
    Ok(DoctorOutcome {
        recall_at_k: hits as f64 / total,
        ndcg_at_k: ndcg_sum / total,
        failures,
    })
}

/// The `weave vector doctor` report, formatted to match `slm`'s doctor
/// output shape.
pub(crate) fn render_doctor(model_id: &str, outcome: &DoctorOutcome) -> String {
    let mut out = format!(
        "model: {model_id}\nRecall@{K}            {:.0}% (target 100%)\nnDCG@{K}               {:.3}\n",
        outcome.recall_at_k * 100.0,
        outcome.ndcg_at_k,
    );
    for failure in &outcome.failures {
        out.push_str(&format!("✗ {failure}\n"));
    }
    out.push_str(if outcome.pass() {
        "→ PASS"
    } else {
        "→ FAIL"
    });
    out
}

#[cfg(test)]
mod tests;
