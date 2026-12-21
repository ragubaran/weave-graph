//! Shared, unconditional (no feature gate) directory-safety check used by
//! every feature that downloads a file into a per-user cache directory
//! before verifying its checksum (`slm`, `vector-bge`). Kept here rather
//! than inside either feature's own module so enabling one never requires
//! the other (Core Invariant 8, feature isolation).

use std::path::Path;

/// Creates `dir` if needed and confirms it is a real, private directory
/// before anything is downloaded into it — not a symlink an attacker
/// planted at this predictable cache path ahead of us (`symlink_metadata`,
/// unlike `metadata`, does not follow a symlink to judge it). `chmod 0700`
/// doubles as an ownership check on Unix: it fails outright if the
/// directory already existed and we don't own it.
pub(crate) fn ensure_private_dir(dir: &Path) -> Result<(), String> {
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

// Explicit path: when included by a bench target (`#[path]` include),
// a bare `mod tests` would resolve relative to the including file.
#[cfg(test)]
#[path = "fs_safety/tests.rs"]
mod tests;
