use super::*;

#[test]
#[cfg(unix)]
fn ensure_private_dir_rejects_a_symlink() {
    let tmp = tempfile::tempdir().unwrap();
    let real_target = tmp.path().join("elsewhere");
    std::fs::create_dir_all(&real_target).unwrap();
    let link = tmp.path().join("cache-link");
    std::os::unix::fs::symlink(&real_target, &link).unwrap();
    let err = ensure_private_dir(&link).unwrap_err();
    assert!(err.contains("not a plain directory"));
}

#[test]
fn ensure_private_dir_accepts_a_plain_directory() {
    let tmp = tempfile::tempdir().unwrap();
    let dir = tmp.path().join("cache");
    ensure_private_dir(&dir).unwrap();
    assert!(dir.is_dir());
}

#[test]
fn ensure_private_dir_is_idempotent() {
    let tmp = tempfile::tempdir().unwrap();
    let dir = tmp.path().join("cache");
    ensure_private_dir(&dir).unwrap();
    ensure_private_dir(&dir).unwrap();
}
