use super::*;

fn report(impacted: usize, modules: Vec<ModuleRow>) -> BlastReport {
    BlastReport {
        base: "main".into(),
        head: "HEAD".into(),
        indexed_sha: Some("abcdef1234567890".into()),
        changed_files: vec!["a.rs".into(), "b.rs".into()],
        impacted: (0..impacted)
            .map(|i| (format!("s{i}"), "a.rs".to_string(), 1))
            .collect(),
        precision: "hunk",
        modules,
        exported_touched: Vec::new(),
        untested_touched: Vec::new(),
        candidate_tests: Vec::new(),
        dynamic_edges: 0,
        unresolved_refs: 0,
    }
}

#[test]
fn plural_adds_an_s_except_for_exactly_one() {
    assert_eq!(plural(0, "file"), "0 files");
    assert_eq!(plural(1, "file"), "1 file");
    assert_eq!(plural(2, "file"), "2 files");
}

#[cfg(feature = "pr-review")]
#[test]
fn facts_line_reports_precision_file_count_and_short_sha() {
    let r = report(3, Vec::new());
    let line = facts_line(&r);
    assert!(line.contains("2 files changed"), "{line}");
    assert!(line.contains("hunk-level precision"), "{line}");
    assert!(line.contains("indexed `abcdef1`"), "{line}");
}

#[test]
fn label_dir_strips_only_a_trailing_numeric_disambiguator() {
    assert_eq!(label_dir("core (2)"), "core");
    assert_eq!(label_dir("core"), "core");
    assert_eq!(label_dir("core (team)"), "core (team)");
}

#[test]
fn top_files_shortens_names_under_the_modules_own_directory() {
    let members = vec![
        "core/a.rs".to_string(),
        "core/b.rs".to_string(),
        "core/c.rs".to_string(),
        "core/d.rs".to_string(),
    ];
    let out = top_files("core", &members);
    assert_eq!(out, "a.rs, b.rs, c.rs, and 1 more");
}

#[test]
fn top_files_keeps_the_full_path_outside_the_modules_directory() {
    let members = vec!["scripts/x.sh".to_string()];
    assert_eq!(top_files("core", &members), "scripts/x.sh");
}

#[test]
fn split_exports_separates_library_api_from_scripts_and_config() {
    let mut r = report(0, Vec::new());
    r.exported_touched = vec![
        ("api_fn".to_string(), "src/lib.rs".to_string(), 1),
        ("key".to_string(), "Cargo.toml".to_string(), 1),
    ];
    let (api, support) = split_exports(&r);
    assert_eq!(api.len(), 1);
    assert_eq!(api[0].0, "api_fn");
    assert_eq!(support.len(), 1);
    assert_eq!(support[0].0, "key");
}

#[test]
fn impact_section_folds_into_a_module_table_past_the_symbol_budget() {
    let modules = vec![(
        "core".to_string(),
        2,
        SYMBOL_BUDGET + 1,
        vec!["core/a.rs".to_string(), "core/b.rs".to_string()],
    )];
    let r = report(SYMBOL_BUDGET + 1, modules);
    let out = impact_section(&r, true);
    assert!(out.contains("Impacted modules"), "{out}");
    assert!(out.contains("| Module | Symbols | Files |"), "{out}");
    assert!(out.contains("| `core` |"), "{out}");
}

#[test]
fn impact_section_lists_symbols_by_file_at_or_under_the_budget() {
    let r = report(3, Vec::new());
    let out = impact_section(&r, false);
    assert!(out.contains("Impacted symbols (3 in"), "{out}");
    assert!(out.contains("`a.rs`"), "{out}");
}

#[test]
fn tests_section_names_a_rust_integration_test_files_run_command() {
    let mut r = report(0, Vec::new());
    r.candidate_tests = vec![("test_it".to_string(), "tests/it.rs".to_string(), 1)];
    let out = tests_section(&r, false);
    assert!(out.contains("Tests to run (1 file"), "{out}");
    assert!(out.contains("cargo test --test it"), "{out}");
}

#[test]
fn run_hint_is_none_outside_a_top_level_tests_directory() {
    assert_eq!(run_hint("src/foo.rs"), None);
    assert_eq!(
        run_hint("tests/it.rs"),
        Some("cargo test --test it".to_string())
    );
}

#[test]
fn exports_section_says_so_plainly_when_nothing_was_edited() {
    let r = report(0, Vec::new());
    assert!(exports_section(&r, true).contains("No exported/public symbols touched"));
}

#[cfg(feature = "pr-review")]
#[test]
fn changed_files_block_is_flat_text_when_collapse_is_off() {
    let r = report(0, Vec::new());
    let out = changed_files_block(&r, false);
    assert!(out.starts_with("Changed files: a.rs, b.rs"), "{out}");
    assert!(!out.contains("<details>"), "{out}");
}
