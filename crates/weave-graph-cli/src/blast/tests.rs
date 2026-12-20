use std::fs;
use std::path::Path;
use std::process::Command;

use super::*;
use crate::git::blast_between;

fn blast_since(root: &Path, base: &str) -> Result<Vec<String>, String> {
    blast_between(root, base, "HEAD")
}

fn git(root: &Path, args: &[&str]) {
    let status = Command::new("git")
        .arg("-C")
        .arg(root)
        .args(args)
        .status()
        .unwrap();
    assert!(status.success(), "git {args:?} failed");
}

fn init_repo() -> tempfile::TempDir {
    let dir = tempfile::tempdir().unwrap();
    git(dir.path(), &["init", "-q", "-b", "main"]);
    git(dir.path(), &["config", "user.email", "test@example.com"]);
    git(dir.path(), &["config", "user.name", "Test"]);
    dir
}

fn commit_all(root: &Path, message: &str) {
    git(root, &["add", "-A"]);
    git(root, &["commit", "-q", "-m", message]);
}

/// A 3-commit PR branch with a `main` that moved after the branch point —
/// the realistic shape `--base` diffing has to handle.
struct PrFixture {
    dir: tempfile::TempDir,
    weave_dir: std::path::PathBuf,
    active_db: std::path::PathBuf,
}

impl PrFixture {
    fn new() -> Self {
        let dir = init_repo();
        // Base: a shared helper plus the PR file, committed on main.
        fs::write(dir.path().join("core.rs"), "fn core() {}\n").unwrap();
        fs::write(
            dir.path().join("feature.rs"),
            "fn feature() { core(); }\nfn feature_caller() { feature(); }\n",
        )
        .unwrap();
        commit_all(dir.path(), "base");
        // PR branch: three commits, each touching only feature.rs.
        git(dir.path(), &["checkout", "-q", "-b", "pr"]);
        for i in 1..=3 {
            let src = fs::read_to_string(dir.path().join("feature.rs")).unwrap();
            fs::write(
                dir.path().join("feature.rs"),
                format!("{src}// pr change {i}\n"),
            )
            .unwrap();
            commit_all(dir.path(), &format!("pr {i}"));
        }
        // main moves after the branch point, touching a different file.
        git(dir.path(), &["checkout", "-q", "main"]);
        fs::write(dir.path().join("unrelated.rs"), "fn unrelated() {}\n").unwrap();
        commit_all(dir.path(), "main moves on");
        git(dir.path(), &["checkout", "-q", "pr"]);

        let weave_dir = dir.path().join(".weave");
        fs::create_dir_all(&weave_dir).unwrap();
        let active_db = weave_dir.join("graph.db");
        Self {
            dir,
            weave_dir,
            active_db,
        }
    }
}

#[test]
fn blast_since_reports_only_pr_side_changes_with_a_moved_main() {
    let fx = PrFixture::new();
    let changed = blast_since(fx.dir.path(), "main").unwrap();
    assert_eq!(changed, vec!["feature.rs".to_string()]);
    assert!(
        !changed.iter().any(|p| p.contains("unrelated")),
        "a moved main must never be blamed on the PR (three-dot diff)"
    );
}

#[test]
fn blast_since_refuses_a_shallow_checkout_with_a_clear_message() {
    let dir = init_repo();
    fs::write(dir.path().join("a.rs"), "fn a() {}\n").unwrap();
    commit_all(dir.path(), "first");
    // `git rev-parse --is-shallow-repository` reports shallow purely on
    // this file's existence — the same signal a real fetch-depth:1 clone
    // produces.
    fs::write(dir.path().join(".git").join("shallow"), "").unwrap();

    let err = blast_since(dir.path(), "main").unwrap_err();
    assert!(err.contains("fetch-depth"), "must name the fix: {err}");
    assert!(err.contains("shallow"), "{err}");
}

#[test]
fn blast_since_names_an_unknown_ref_clearly() {
    let dir = init_repo();
    fs::write(dir.path().join("a.rs"), "fn a() {}\n").unwrap();
    commit_all(dir.path(), "first");

    let err = blast_since(dir.path(), "no-such-ref").unwrap_err();
    assert!(
        err.contains("no-such-ref") && err.contains("valid ref"),
        "{err}"
    );
}

/// End-to-end through the compiled command path: a moved `main` produces
/// a comment covering only the PR's own changes.
#[test]
fn blast_comment_covers_only_the_prs_own_changes() {
    let fx = PrFixture::new();
    let root = fx.dir.path();

    // Index the graph at the PR HEAD.
    fs::create_dir_all(&fx.weave_dir).unwrap();
    let files = ["core.rs", "feature.rs"]
        .iter()
        .map(|f| root.join(f))
        .collect::<Vec<_>>();
    crate::index::full_reindex(root, &fx.weave_dir, &fx.active_db, &files).unwrap();

    let out_path = root.join("blast.md");
    cmd_blast(
        root,
        "main",
        "md",
        Some(&out_path),
        "2",
        "callers",
        BlastWaiver::default(),
    )
    .unwrap();
    let md = fs::read_to_string(&out_path).unwrap();

    assert!(md.contains("`main`...`HEAD`"), "{md}");
    assert!(md.contains("feature.rs"), "{md}");
    assert!(
        md.contains("feature_caller"),
        "downstream symbol listed: {md}"
    );
    assert!(
        !md.contains("unrelated"),
        "main's own commit must not appear: {md}"
    );
}

#[test]
fn blast_json_format_is_parseable_and_carries_the_impacted_set() {
    let fx = PrFixture::new();
    let root = fx.dir.path();

    fs::create_dir_all(&fx.weave_dir).unwrap();
    let files = ["core.rs", "feature.rs"]
        .iter()
        .map(|f| root.join(f))
        .collect::<Vec<_>>();
    crate::index::full_reindex(root, &fx.weave_dir, &fx.active_db, &files).unwrap();

    let out_path = root.join("blast.json");
    cmd_blast(
        root,
        "main",
        "json",
        Some(&out_path),
        "2",
        "callers",
        BlastWaiver::default(),
    )
    .unwrap();
    let parsed: serde_json::Value =
        serde_json::from_str(&fs::read_to_string(&out_path).unwrap()).unwrap();
    assert_eq!(parsed["base"], "main");
    assert!(parsed["impacted_count"].as_u64().unwrap() >= 1);
    let symbols: Vec<&str> = parsed["impacted_symbols"]
        .as_array()
        .unwrap()
        .iter()
        .map(|v| v["symbol"].as_str().unwrap())
        .collect();
    assert!(symbols.contains(&"feature_caller"), "{parsed}");
}

/// Two changed files whose transitive reachability overlaps at one shared
/// target — pins that unioning `RoaringBitmap`s across touched nodes
/// (rather than the previous `HashSet<u32>::extend` per node) still
/// produces the correct, deduped impacted set: both callers present,
/// `shared` counted once despite being reached from both.
#[test]
fn blast_unions_reachability_across_multiple_touched_files_without_duplicates() {
    let dir = init_repo();
    fs::write(dir.path().join("shared.rs"), "pub fn shared() {}\n").unwrap();
    fs::write(
        dir.path().join("caller_a.rs"),
        "fn caller_a() { shared(); }\n",
    )
    .unwrap();
    fs::write(
        dir.path().join("caller_b.rs"),
        "fn caller_b() { shared(); }\n",
    )
    .unwrap();
    commit_all(dir.path(), "base");
    git(dir.path(), &["checkout", "-q", "-b", "pr"]);
    // Touch both caller files on the PR side — neither shared.rs.
    fs::write(
        dir.path().join("caller_a.rs"),
        "fn caller_a() { shared(); }\n// pr change\n",
    )
    .unwrap();
    fs::write(
        dir.path().join("caller_b.rs"),
        "fn caller_b() { shared(); }\n// pr change\n",
    )
    .unwrap();
    commit_all(dir.path(), "pr change");

    let root = dir.path();
    let weave_dir = root.join(".weave");
    fs::create_dir_all(&weave_dir).unwrap();
    let active_db = weave_dir.join("graph.db");
    let files = ["shared.rs", "caller_a.rs", "caller_b.rs"]
        .iter()
        .map(|f| root.join(f))
        .collect::<Vec<_>>();
    crate::index::full_reindex(root, &weave_dir, &active_db, &files).unwrap();

    let out_path = root.join("blast.json");
    cmd_blast(
        root,
        "main",
        "json",
        Some(&out_path),
        "2",
        "callees",
        BlastWaiver::default(),
    )
    .unwrap();
    let parsed: serde_json::Value =
        serde_json::from_str(&fs::read_to_string(&out_path).unwrap()).unwrap();
    let symbols: Vec<&str> = parsed["impacted_symbols"]
        .as_array()
        .unwrap()
        .iter()
        .map(|v| v["symbol"].as_str().unwrap())
        .collect();

    assert!(symbols.contains(&"caller_a"), "{parsed}");
    assert!(symbols.contains(&"caller_b"), "{parsed}");
    assert_eq!(
        symbols.iter().filter(|s| **s == "shared").count(),
        1,
        "shared is reachable from both touched callers — must appear exactly \
         once in the union, not once per touched file: {parsed}"
    );
}

#[test]
fn blast_with_an_unknown_format_is_a_clear_error() {
    let fx = PrFixture::new();
    assert!(
        cmd_blast(
            fx.dir.path(),
            "main",
            "xml",
            None,
            "2",
            "callers",
            BlastWaiver::default(),
        )
        .is_err()
    );
}

/// `--depth` bounds transitive reachability: a 3-hop call chain, each hop
/// in its own file so only `touched.rs` is directly touched by the diff —
/// `hop1`/`hop2`/`hop3` are reached purely via traversal, not file-level
/// marking. Fully visible at `"all"` but truncated at `"1"`.
#[test]
fn blast_depth_flag_bounds_transitive_reachability() {
    let dir = init_repo();
    fs::write(dir.path().join("touched.rs"), "fn touched() { hop1(); }\n").unwrap();
    fs::write(dir.path().join("hop1.rs"), "fn hop1() { hop2(); }\n").unwrap();
    fs::write(dir.path().join("hop2.rs"), "fn hop2() { hop3(); }\n").unwrap();
    fs::write(dir.path().join("hop3.rs"), "fn hop3() {}\n").unwrap();
    commit_all(dir.path(), "base");
    git(dir.path(), &["checkout", "-q", "-b", "pr"]);
    fs::write(
        dir.path().join("touched.rs"),
        "fn touched() { hop1(); /* pr */ }\n",
    )
    .unwrap();
    commit_all(dir.path(), "pr change");

    let root = dir.path();
    let weave_dir = root.join(".weave");
    fs::create_dir_all(&weave_dir).unwrap();
    let active_db = weave_dir.join("graph.db");
    let files = ["touched.rs", "hop1.rs", "hop2.rs", "hop3.rs"]
        .iter()
        .map(|f| root.join(f))
        .collect::<Vec<_>>();
    crate::index::full_reindex(root, &weave_dir, &active_db, &files).unwrap();

    let symbols_at = |depth: &str| -> Vec<String> {
        let out_path = root.join(format!("blast_{depth}.json"));
        cmd_blast(
            root,
            "main",
            "json",
            Some(&out_path),
            depth,
            "callees",
            BlastWaiver::default(),
        )
        .unwrap();
        let parsed: serde_json::Value =
            serde_json::from_str(&fs::read_to_string(&out_path).unwrap()).unwrap();
        parsed["impacted_symbols"]
            .as_array()
            .unwrap()
            .iter()
            .map(|v| v["symbol"].as_str().unwrap().to_string())
            .collect()
    };

    // touched --(1 hop)--> hop1 --(1 hop)--> hop2 --(1 hop)--> hop3.
    // depth 1 reaches hop1 but not hop2/hop3.
    let shallow = symbols_at("1");
    assert!(shallow.contains(&"hop1".to_string()), "{shallow:?}");
    assert!(!shallow.contains(&"hop2".to_string()), "{shallow:?}");
    assert!(!shallow.contains(&"hop3".to_string()), "{shallow:?}");

    let unbounded = symbols_at("all");
    assert!(unbounded.contains(&"hop3".to_string()), "{unbounded:?}");
}

/// `--direction callers` (the default): a 2-hop caller chain, upstream of
/// the touched symbol — `up1`/`up2` are reached
/// purely via reverse traversal, never by file-level touch marking (each
/// hop lives in its own file, only `touched.rs` is in the diff).
#[test]
fn blast_direction_callers_is_the_default_and_finds_upstream_callers() {
    let dir = init_repo();
    fs::write(dir.path().join("touched.rs"), "fn touched() {}\n").unwrap();
    fs::write(dir.path().join("up1.rs"), "fn up1() { touched(); }\n").unwrap();
    fs::write(dir.path().join("up2.rs"), "fn up2() { up1(); }\n").unwrap();
    commit_all(dir.path(), "base");
    git(dir.path(), &["checkout", "-q", "-b", "pr"]);
    fs::write(dir.path().join("touched.rs"), "fn touched() { /* pr */ }\n").unwrap();
    commit_all(dir.path(), "pr change");

    let root = dir.path();
    let weave_dir = root.join(".weave");
    fs::create_dir_all(&weave_dir).unwrap();
    let active_db = weave_dir.join("graph.db");
    let files = ["touched.rs", "up1.rs", "up2.rs"]
        .iter()
        .map(|f| root.join(f))
        .collect::<Vec<_>>();
    crate::index::full_reindex(root, &weave_dir, &active_db, &files).unwrap();

    let symbols_with = |direction: &str| -> Vec<String> {
        let out_path = root.join(format!("blast_{direction}.json"));
        cmd_blast(
            root,
            "main",
            "json",
            Some(&out_path),
            "2",
            direction,
            BlastWaiver::default(),
        )
        .unwrap();
        let parsed: serde_json::Value =
            serde_json::from_str(&fs::read_to_string(&out_path).unwrap()).unwrap();
        parsed["impacted_symbols"]
            .as_array()
            .unwrap()
            .iter()
            .map(|v| v["symbol"].as_str().unwrap().to_string())
            .collect()
    };

    let default_out = root.join("blast_default.json");
    cmd_blast(
        root,
        "main",
        "json",
        Some(&default_out),
        "2",
        "callers",
        BlastWaiver::default(),
    )
    .unwrap();
    let callers = symbols_with("callers");
    assert!(callers.contains(&"up1".to_string()), "{callers:?}");
    assert!(callers.contains(&"up2".to_string()), "{callers:?}");

    // Same fixture under `--direction callees`: touched calls nothing, so
    // neither up1 nor up2 (its callers, not its callees) show up.
    let callees = symbols_with("callees");
    assert!(!callees.contains(&"up1".to_string()), "{callees:?}");
    assert!(!callees.contains(&"up2".to_string()), "{callees:?}");
}

/// `--direction both` unions callers and callees: a symbol with one
/// upstream caller and one downstream callee surfaces both under `both`,
/// but only its own side under `callers`/`callees` alone.
#[test]
fn blast_direction_both_unions_callers_and_callees() {
    let dir = init_repo();
    fs::write(dir.path().join("up.rs"), "fn up() { touched(); }\n").unwrap();
    fs::write(dir.path().join("touched.rs"), "fn touched() { down(); }\n").unwrap();
    fs::write(dir.path().join("down.rs"), "fn down() {}\n").unwrap();
    commit_all(dir.path(), "base");
    git(dir.path(), &["checkout", "-q", "-b", "pr"]);
    fs::write(
        dir.path().join("touched.rs"),
        "fn touched() { down(); /* pr */ }\n",
    )
    .unwrap();
    commit_all(dir.path(), "pr change");

    let root = dir.path();
    let weave_dir = root.join(".weave");
    fs::create_dir_all(&weave_dir).unwrap();
    let active_db = weave_dir.join("graph.db");
    let files = ["up.rs", "touched.rs", "down.rs"]
        .iter()
        .map(|f| root.join(f))
        .collect::<Vec<_>>();
    crate::index::full_reindex(root, &weave_dir, &active_db, &files).unwrap();

    let symbols_with = |direction: &str| -> Vec<String> {
        let out_path = root.join(format!("blast_{direction}.json"));
        cmd_blast(
            root,
            "main",
            "json",
            Some(&out_path),
            "1",
            direction,
            BlastWaiver::default(),
        )
        .unwrap();
        let parsed: serde_json::Value =
            serde_json::from_str(&fs::read_to_string(&out_path).unwrap()).unwrap();
        parsed["impacted_symbols"]
            .as_array()
            .unwrap()
            .iter()
            .map(|v| v["symbol"].as_str().unwrap().to_string())
            .collect()
    };

    let callers = symbols_with("callers");
    assert!(callers.contains(&"up".to_string()), "{callers:?}");
    assert!(!callers.contains(&"down".to_string()), "{callers:?}");

    let callees = symbols_with("callees");
    assert!(!callees.contains(&"up".to_string()), "{callees:?}");
    assert!(callees.contains(&"down".to_string()), "{callees:?}");

    let both = symbols_with("both");
    assert!(both.contains(&"up".to_string()), "{both:?}");
    assert!(both.contains(&"down".to_string()), "{both:?}");
}

#[test]
fn blast_with_an_unknown_direction_is_a_clear_error() {
    let fx = PrFixture::new();
    let root = fx.dir.path();
    fs::create_dir_all(&fx.weave_dir).unwrap();
    let files = ["core.rs", "feature.rs"]
        .iter()
        .map(|f| root.join(f))
        .collect::<Vec<_>>();
    crate::index::full_reindex(root, &fx.weave_dir, &fx.active_db, &files).unwrap();

    let err = cmd_blast(
        root,
        "main",
        "json",
        None,
        "2",
        "sideways",
        BlastWaiver::default(),
    )
    .unwrap_err()
    .to_string();
    assert!(
        err.contains("sideways") && err.contains("direction"),
        "{err}"
    );
}

/// Editing only a private helper must never flag the exported-contract
/// section — `check-contracts`' hash is exported-signatures-only, so a
/// private-only diff genuinely cannot move it.
#[test]
fn blast_reports_no_exported_symbols_touched_when_only_a_private_fn_changes() {
    let dir = init_repo();
    fs::write(dir.path().join("internal.rs"), "fn helper() {}\n").unwrap();
    commit_all(dir.path(), "base");
    git(dir.path(), &["checkout", "-q", "-b", "pr"]);
    fs::write(dir.path().join("internal.rs"), "fn helper() { /* pr */ }\n").unwrap();
    commit_all(dir.path(), "pr change");

    let root = dir.path();
    let weave_dir = root.join(".weave");
    fs::create_dir_all(&weave_dir).unwrap();
    let active_db = weave_dir.join("graph.db");
    let files = vec![root.join("internal.rs")];
    crate::index::full_reindex(root, &weave_dir, &active_db, &files).unwrap();

    let out_path = root.join("blast.json");
    cmd_blast(
        root,
        "main",
        "json",
        Some(&out_path),
        "2",
        "callers",
        BlastWaiver::default(),
    )
    .unwrap();
    let parsed: serde_json::Value =
        serde_json::from_str(&fs::read_to_string(&out_path).unwrap()).unwrap();
    assert_eq!(
        parsed["exported_touched"].as_array().unwrap().len(),
        0,
        "{parsed}"
    );

    let md_path = root.join("blast.md");
    cmd_blast(
        root,
        "main",
        "md",
        Some(&md_path),
        "2",
        "callers",
        BlastWaiver::default(),
    )
    .unwrap();
    let md = fs::read_to_string(&md_path).unwrap();
    assert!(
        md.contains("No exported/public symbols touched"),
        "private-only diff must say so plainly: {md}"
    );
}

/// Editing a `pub fn` surfaces it in both the markdown warning section and
/// the JSON `exported_touched` array — the signal a reviewer (or a linked
/// consumer re-running `weave check-contracts`) actually needs.
#[test]
fn blast_flags_a_directly_edited_pub_fn_as_exported_contract_surface_touched() {
    let dir = init_repo();
    fs::write(dir.path().join("api.rs"), "pub fn public_api() {}\n").unwrap();
    commit_all(dir.path(), "base");
    git(dir.path(), &["checkout", "-q", "-b", "pr"]);
    fs::write(
        dir.path().join("api.rs"),
        "pub fn public_api(extra: u32) {}\n",
    )
    .unwrap();
    commit_all(dir.path(), "pr change");

    let root = dir.path();
    let weave_dir = root.join(".weave");
    fs::create_dir_all(&weave_dir).unwrap();
    let active_db = weave_dir.join("graph.db");
    let files = vec![root.join("api.rs")];
    crate::index::full_reindex(root, &weave_dir, &active_db, &files).unwrap();

    let out_path = root.join("blast.json");
    cmd_blast(
        root,
        "main",
        "json",
        Some(&out_path),
        "2",
        "callers",
        BlastWaiver::default(),
    )
    .unwrap();
    let parsed: serde_json::Value =
        serde_json::from_str(&fs::read_to_string(&out_path).unwrap()).unwrap();
    let exported: Vec<&str> = parsed["exported_touched"]
        .as_array()
        .unwrap()
        .iter()
        .map(|v| v["symbol"].as_str().unwrap())
        .collect();
    assert!(exported.contains(&"public_api"), "{parsed}");

    let md_path = root.join("blast.md");
    cmd_blast(
        root,
        "main",
        "md",
        Some(&md_path),
        "2",
        "callers",
        BlastWaiver::default(),
    )
    .unwrap();
    let md = fs::read_to_string(&md_path).unwrap();
    assert!(md.contains("Exported API touched"), "{md}");
    assert!(md.contains("public_api"), "{md}");
}

// ─── waiver mechanisms ───────────────────────────────────────────────────────

#[test]
fn skip_flag_without_a_reason_is_a_clear_error() {
    let dir = tempfile::tempdir().unwrap();
    let err = cmd_blast(
        dir.path(),
        "main",
        "md",
        None,
        "2",
        "callers",
        BlastWaiver {
            skip: true,
            reason: None,
            as_subject: None,
            skip_env: None,
        },
    )
    .unwrap_err();
    assert!(err.to_string().contains("--reason"), "{err}");
}

/// `--skip` never even opens the graph — it works on a directory with no
/// index (or no git repo) at all, since the whole point is to bypass the
/// computation, not merely to report a fast "no changes."
#[test]
fn skip_flag_with_a_reason_bypasses_computation_entirely() {
    let dir = tempfile::tempdir().unwrap();
    let out_path = dir.path().join("blast.md");
    cmd_blast(
        dir.path(),
        "main",
        "md",
        Some(&out_path),
        "2",
        "callers",
        BlastWaiver {
            skip: true,
            reason: Some("hotfix, no time to wait on CI"),
            as_subject: None,
            skip_env: None,
        },
    )
    .unwrap();
    let md = fs::read_to_string(&out_path).unwrap();
    assert!(md.contains("Waiver Notice"), "{md}");
    assert!(md.contains("hotfix, no time to wait on CI"), "{md}");
}

#[test]
fn weave_skip_blast_env_var_bypasses_without_requiring_a_reason() {
    let dir = tempfile::tempdir().unwrap();
    let out_path = dir.path().join("blast.json");
    cmd_blast(
        dir.path(),
        "main",
        "json",
        Some(&out_path),
        "2",
        "callers",
        BlastWaiver {
            skip: false,
            reason: None,
            as_subject: None,
            skip_env: Some("1"),
        },
    )
    .unwrap();
    let parsed: serde_json::Value =
        serde_json::from_str(&fs::read_to_string(&out_path).unwrap()).unwrap();
    assert_eq!(parsed["skipped"], true, "{parsed}");
}

#[cfg(feature = "rbac")]
#[test]
fn skip_is_refused_when_the_bound_identity_lacks_the_allow_drift_role() {
    let dir = tempfile::tempdir().unwrap();
    fs::create_dir_all(dir.path().join(".weave")).unwrap();
    fs::write(
        dir.path().join(".weave").join("config.toml"),
        "mode = \"single\"\n\n[rbac.users]\n\"contractor-bot\" = [\"contractor\"]\n",
    )
    .unwrap();

    let err = cmd_blast(
        dir.path(),
        "main",
        "md",
        None,
        "2",
        "callers",
        BlastWaiver {
            skip: true,
            reason: Some("trying to sneak this through"),
            as_subject: Some("contractor-bot"),
            skip_env: None,
        },
    )
    .unwrap_err();
    assert!(err.to_string().contains("not authorized"), "{err}");
}

#[test]
fn blast_includes_indexed_sha_candidate_tests_and_uncertainty_counts() {
    let dir = init_repo();
    fs::write(
        dir.path().join("src_mod.rs"),
        "pub fn compute_val(x: i32) -> i32 { x + 1 }\n",
    )
    .unwrap();
    fs::create_dir_all(dir.path().join("tests")).unwrap();
    fs::write(
        dir.path().join("tests/mod_test.rs"),
        "fn test_compute_val() { let _ = compute_val(1); }\n",
    )
    .unwrap();
    commit_all(dir.path(), "base");
    git(dir.path(), &["checkout", "-q", "-b", "pr"]);
    fs::write(
        dir.path().join("src_mod.rs"),
        "pub fn compute_val(x: i32) -> i32 { let _ = phantom_missing(); x + 2 }\n",
    )
    .unwrap();
    commit_all(dir.path(), "edit src_mod");

    let root = dir.path();
    let weave_dir = root.join(".weave");
    fs::create_dir_all(&weave_dir).unwrap();
    let active_db = weave_dir.join("graph.db");
    let files = [root.join("src_mod.rs"), root.join("tests/mod_test.rs")];
    crate::index::full_reindex(root, &weave_dir, &active_db, &files).unwrap();
    crate::cache::write_last_indexed_sha(&weave_dir, "deadbeef1234").unwrap();

    let report = compute(root, "main", "all", "callers").unwrap();
    assert_eq!(report.indexed_sha.as_deref(), Some("deadbeef1234"));
    assert!(
        report
            .candidate_tests
            .iter()
            .any(|(s, p, _)| s == "test_compute_val" && p == "tests/mod_test.rs"),
        "expected test_compute_val in candidate_tests: {:?}",
        report.candidate_tests
    );
    assert!(report.unresolved_refs >= 1);

    let json = report_to_json(&report);
    assert_eq!(json["indexed_sha"], "deadbeef1234");
    assert!(
        !json["candidate_tests"].as_array().unwrap().is_empty(),
        "{json}"
    );
    let md = render_markdown(&report);
    assert!(md.contains("Indexed revision: `deadbeef1234`"), "{md}");
    assert!(md.contains("Tests to run ("), "{md}");
    assert!(md.contains("Uncertainty:"), "{md}");
}

#[test]
fn blast_candidate_tests_respect_rbac_visibility() {
    use weave_graph_core::Node;
    let visible = vec![Node {
        id: 1,
        repo_id: "local".into(),
        path: "tests/public_test.rs".into(),
        symbol: "test_visible".into(),
        kind: "function".into(),
        line_start: 1,
        line_end: 5,
        signature: "fn test_visible()".into(),
    }];
    let mut impacted_ids = std::collections::HashSet::new();
    impacted_ids.insert(1);
    // Node id 2 (masked out before collect_candidate_tests) must never leak.
    impacted_ids.insert(2);
    let candidates = collect_candidate_tests(&visible, &impacted_ids);
    assert_eq!(candidates.len(), 1);
    assert_eq!(candidates[0].0, "test_visible");
}

/// P19.13: a directly-edited exported symbol with a real test caller
/// (found through the graph, not by naming convention alone) is never
/// flagged; a sibling with the same visibility and no caller at all is.
#[test]
fn untested_touched_flags_an_exported_symbol_with_no_test_caller() {
    let dir = init_repo();
    fs::write(
        dir.path().join("api.rs"),
        "pub fn do_thing() {}\npub fn untested_thing() {}\n",
    )
    .unwrap();
    fs::write(
        dir.path().join("caller.rs"),
        "fn test_do_thing() { do_thing(); }\n",
    )
    .unwrap();
    commit_all(dir.path(), "base");
    git(dir.path(), &["checkout", "-q", "-b", "pr"]);
    fs::write(
        dir.path().join("api.rs"),
        "pub fn do_thing() { /* pr */ }\npub fn untested_thing() { /* pr */ }\n",
    )
    .unwrap();
    commit_all(dir.path(), "pr change");

    let root = dir.path();
    let weave_dir = root.join(".weave");
    fs::create_dir_all(&weave_dir).unwrap();
    let active_db = weave_dir.join("graph.db");
    let files = ["api.rs", "caller.rs"]
        .iter()
        .map(|f| root.join(f))
        .collect::<Vec<_>>();
    crate::index::full_reindex(root, &weave_dir, &active_db, &files).unwrap();

    let report = compute(root, "main", "1", "callers").unwrap();
    let flagged: Vec<&str> = report
        .untested_touched
        .iter()
        .map(|(s, _, _)| s.as_str())
        .collect();
    assert!(
        !flagged.contains(&"do_thing"),
        "do_thing has a real test caller, must not be flagged: {flagged:?}"
    );
    assert!(
        flagged.contains(&"untested_thing"),
        "untested_thing has no caller at all, must be flagged: {flagged:?}"
    );
}

// ─── hunk-level precision ────────────────────────────────────────────────────

fn node(id: NodeId, symbol: &str, lines: (u32, u32)) -> Node {
    Node {
        id,
        repo_id: "local".into(),
        path: "greeter.py".into(),
        symbol: symbol.into(),
        kind: "function".into(),
        line_start: lines.0,
        line_end: lines.1,
        signature: String::new(),
    }
}

fn nested_nodes() -> Vec<Node> {
    vec![
        node(1, "Greeter", (1, 7)),
        node(2, "Greeter.hello", (2, 3)),
        node(3, "Greeter.bye", (5, 6)),
    ]
}

fn touched_names(nodes: &[Node], hunks: Option<&Hunks>) -> (Vec<String>, &'static str) {
    let changed: HashSet<&str> = ["greeter.py"].into_iter().collect();
    let (touched, precision) = touched_nodes(nodes, &changed, hunks);
    (
        touched.iter().map(|n| n.symbol.clone()).collect(),
        precision,
    )
}

fn hunks_at(ranges: &[(u32, u32)]) -> Hunks {
    [("greeter.py".to_string(), ranges.to_vec())]
        .into_iter()
        .collect()
}

#[test]
fn touched_nodes_keeps_the_innermost_symbol_of_a_nested_edit() {
    let nodes = nested_nodes();
    assert_eq!(
        touched_names(&nodes, Some(&hunks_at(&[(3, 3)]))),
        (vec!["Greeter.hello".to_string()], "hunk"),
        "a method edit must not touch its enclosing class"
    );
    assert_eq!(
        touched_names(&nodes, Some(&hunks_at(&[(4, 4)]))).0,
        vec!["Greeter".to_string()],
        "a class-level line outside every method touches the class"
    );
    assert!(
        touched_names(&nodes, Some(&hunks_at(&[(9, 9)])))
            .0
            .is_empty(),
        "a hunk past every symbol touches nothing"
    );
}

#[test]
fn touched_nodes_falls_back_to_every_symbol_of_a_file_without_hunks() {
    let nodes = nested_nodes();
    let all: Vec<String> = nodes.iter().map(|n| n.symbol.clone()).collect();
    assert_eq!(touched_names(&nodes, None), (all.clone(), "file"));
    assert_eq!(
        touched_names(&nodes, Some(&Hunks::new())),
        (all, "file"),
        "a changed file missing from the hunk map keeps file-level marking"
    );
}

/// Two independent fns in one file, each with its own caller elsewhere;
/// the PR edits the body of `edited` only.
fn two_symbol_pr() -> (tempfile::TempDir, std::path::PathBuf) {
    let dir = init_repo();
    fs::write(
        dir.path().join("lib.rs"),
        "fn edited() {}\nfn untouched() {}\n",
    )
    .unwrap();
    fs::write(
        dir.path().join("callers.rs"),
        "fn calls_edited() { edited(); }\nfn calls_untouched() { untouched(); }\n",
    )
    .unwrap();
    commit_all(dir.path(), "base");
    git(dir.path(), &["checkout", "-q", "-b", "pr"]);
    fs::write(
        dir.path().join("lib.rs"),
        "fn edited() { let _ = 1; }\nfn untouched() {}\n",
    )
    .unwrap();
    commit_all(dir.path(), "edit one fn");

    let root = dir.path();
    let weave_dir = root.join(".weave");
    fs::create_dir_all(&weave_dir).unwrap();
    let files = [root.join("lib.rs"), root.join("callers.rs")];
    crate::index::full_reindex(root, &weave_dir, &weave_dir.join("graph.db"), &files).unwrap();
    (dir, weave_dir)
}

fn impacted_names(report: &BlastReport) -> Vec<&str> {
    report.impacted.iter().map(|(s, _, _)| s.as_str()).collect()
}

#[test]
fn hunk_precision_touches_only_the_edited_symbol_in_a_multi_symbol_file() {
    let (dir, weave_dir) = two_symbol_pr();
    let head = crate::git::current_sha(dir.path()).unwrap();
    crate::cache::write_last_indexed_sha(&weave_dir, &head).unwrap();

    let report = compute(dir.path(), "main", "2", "callers").unwrap();
    let impacted = impacted_names(&report);
    assert_eq!(report.precision, "hunk");
    assert!(impacted.contains(&"calls_edited"), "{impacted:?}");
    assert!(
        !impacted.contains(&"untouched") && !impacted.contains(&"calls_untouched"),
        "an unedited sibling in the same file must not be touched: {impacted:?}"
    );
    assert!(render_markdown(&report).contains("Hunk-level precision"));
    assert_eq!(report_to_json(&report)["precision"], "hunk");
}

#[test]
fn hunk_precision_falls_back_to_file_level_when_the_index_is_from_another_commit() {
    let (dir, weave_dir) = two_symbol_pr();
    let base = crate::git::resolve_sha(dir.path(), "main").unwrap();
    crate::cache::write_last_indexed_sha(&weave_dir, &base).unwrap();

    let report = compute(dir.path(), "main", "2", "callers").unwrap();
    assert_eq!(report.precision, "file");
    assert!(impacted_names(&report).contains(&"calls_untouched"));
    assert!(render_markdown(&report).contains("File-level precision"));
}

#[test]
fn hunk_precision_falls_back_for_a_changed_file_with_uncommitted_edits() {
    let (dir, weave_dir) = two_symbol_pr();
    let head = crate::git::current_sha(dir.path()).unwrap();
    crate::cache::write_last_indexed_sha(&weave_dir, &head).unwrap();
    fs::write(
        dir.path().join("lib.rs"),
        "fn edited() { let _ = 1; }\nfn untouched() { /* wip */ }\n",
    )
    .unwrap();

    let report = compute(dir.path(), "main", "2", "callers").unwrap();
    assert_eq!(report.precision, "file");
    assert!(impacted_names(&report).contains(&"calls_untouched"));
}

// ─── candidate tests & bounded markdown ──────────────────────────────────────

#[test]
fn is_test_path_recognizes_rust_jvm_jest_and_rspec_layouts() {
    let tests = [
        "crates/x/src/blast/tests.rs",
        "src/test.rs",
        "src/test/java/FooTest.java",
        "test/helper.js",
        "web/__tests__/app.js",
        "spec/models/user_spec.rb",
        "tests/it.rs",
        "pkg/foo_test.go",
        "a.spec.ts",
        "test_mod.py",
    ];
    for path in tests {
        assert!(is_test_path(path), "{path}");
    }
    for path in [
        "src/lib.rs",
        "src/testing.rs",
        "src/contest/mod.rs",
        "attest/x.rs",
    ] {
        assert!(!is_test_path(path), "{path}");
    }
}

#[test]
fn markdown_caps_changed_files_and_names_each_modules_top_files() {
    let files: Vec<String> = (0..30).map(|i| format!("f{i:02}.rs")).collect();
    let report = BlastReport {
        base: "main".into(),
        head: "HEAD".into(),
        indexed_sha: None,
        changed_files: files.clone(),
        impacted: (0..=SYMBOL_BUDGET)
            .map(|i| (format!("s{i}"), "f00.rs".to_string(), 1))
            .collect(),
        precision: "file",
        modules: vec![("core".to_string(), 30, SYMBOL_BUDGET + 1, files.clone())],
        exported_touched: Vec::new(),
        untested_touched: Vec::new(),
        candidate_tests: Vec::new(),
        dynamic_edges: 0,
        unresolved_refs: 0,
    };
    let md = render_markdown(&report);
    assert!(
        md.contains("f19.rs, and 10 more"),
        "changed-files line still caps at 20: {md}"
    );
    assert!(!md.contains("f20.rs"), "{md}");
    assert!(md.contains("| `core` |"), "module table row: {md}");
    assert!(
        md.contains("f00.rs, f01.rs, f02.rs, and 27 more"),
        "a module row names only its top files, not every member: {md}"
    );
    assert_eq!(
        report_to_json(&report)["changed_files"]
            .as_array()
            .unwrap()
            .len(),
        30
    );
}
