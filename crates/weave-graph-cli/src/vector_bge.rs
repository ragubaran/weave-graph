//! `vector-bge` feature: downloads and verifies the three local files
//! `BgeEmbeddingProvider` needs (`config.json`, `tokenizer.json`,
//! `model.safetensors`), mirroring `slm.rs`'s `pull_model` discipline —
//! no auto-fetch, and no hardcoded "known good" checksum baked into this
//! binary: the caller supplies the publisher's sha256 for every file.

use std::path::{Path, PathBuf};
use std::process::Command;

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

/// `$XDG_CACHE_HOME/weave/bge/<model>/`. Unlike `slm::models_dir`, this
/// never falls back to the world-writable shared temp directory: with no
/// per-user cache root resolvable, pulling a model is refused outright
/// rather than writing into `/tmp`, where another local user could plant
/// a symlink at the predictable path first.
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

/// Creates `dir` if needed and confirms it is a real, private directory
/// before anything is downloaded into it — not a symlink an attacker
/// planted at this predictable cache path ahead of us (`symlink_metadata`,
/// unlike `metadata`, does not follow a symlink to judge it). `chmod 0700`
/// doubles as an ownership check on Unix: it fails outright if the
/// directory already existed and we don't own it.
fn ensure_private_dir(dir: &Path) -> Result<(), String> {
    std::fs::create_dir_all(dir).map_err(|e| format!("creating {}: {e}", dir.display()))?;
    let meta =
        std::fs::symlink_metadata(dir).map_err(|e| format!("checking {}: {e}", dir.display()))?;
    if meta.file_type().is_symlink() || !meta.is_dir() {
        return Err(format!(
            "{} is not a plain directory; refusing to use it",
            dir.display()
        ));
    }
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(dir, std::fs::Permissions::from_mode(0o700))
            .map_err(|e| format!("restricting permissions on {}: {e}", dir.display()))?;
    }
    Ok(())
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
    ensure_private_dir(dir)?;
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

#[cfg(test)]
mod tests;
