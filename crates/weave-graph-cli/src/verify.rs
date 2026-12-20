//! Deterministic pre-flight verification: phantom symbols, submodule
//! boundaries, guard allowlists, secret patterns, and Rust invariants.
//! Tri-state: `Pass` (0), `Fail` (1), or `Incomplete` (2).

use std::collections::HashMap;
use std::path::Path;

use weave_graph_core::{Edge, Node, Storage};
use weave_graph_parse::Language;
use weave_graph_parse::contract::{short_name, visibility_rule};

use crate::contracts::SubmoduleDrift;
use crate::git::{self, Submodule, SubmoduleState};

pub(crate) const CONTRACTS_FILE: &str = ".weave/contracts.yml";

/// One declared guard: every direct caller of `symbol` must appear in
/// `allowed_callers`, or `required_guard_violations` reports it. Both
/// fields are monikers — `weave_graph_parse::moniker::build`'s own
/// `"{path}#{qualified_symbol}"` format, the same stable identity the
/// resolver already uses, not an invented identifier scheme.
#[derive(Debug, Clone, PartialEq, Eq)]
#[cfg_attr(feature = "policy-lint", derive(serde::Deserialize))]
pub(crate) struct RequiredGuardSpec {
    pub(crate) symbol: String,
    #[cfg_attr(feature = "policy-lint", serde(default))]
    pub(crate) allowed_callers: Vec<String>,
}

/// Declarative verification toggles loaded from `.weave/contracts.yml`.
/// Every field defaults to its most-verifying setting so an absent config
/// preserves strict verification behavior.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct VerifyConfig {
    pub(crate) enforce_submodule_visibility: bool,
    pub(crate) reject_dirty_working_tree: bool,
    pub(crate) qualify_changed_commits: bool,
    pub(crate) reject_unresolved_phantom_symbols: bool,
    pub(crate) phantom_symbol_exempt_globs: Vec<String>,
    pub(crate) required_guards: Vec<RequiredGuardSpec>,
    pub(crate) enforce_secret_patterns: bool,
    pub(crate) enforce_unsafe_surface: bool,
    pub(crate) enforce_suppression_citations: bool,
    pub(crate) ai_invariant_exempt_globs: Vec<String>,
}

impl Default for VerifyConfig {
    fn default() -> Self {
        Self {
            enforce_submodule_visibility: true,
            reject_dirty_working_tree: true,
            qualify_changed_commits: true,
            reject_unresolved_phantom_symbols: true,
            phantom_symbol_exempt_globs: Vec::new(),
            required_guards: Vec::new(),
            enforce_secret_patterns: true,
            enforce_unsafe_surface: true,
            enforce_suppression_citations: true,
            ai_invariant_exempt_globs: Vec::new(),
        }
    }
}

/// Matches simple `prefix/**` directory globs or exact paths.
fn glob_matches(pattern: &str, path: &str) -> bool {
    match pattern.strip_suffix("/**") {
        Some(prefix) => path == prefix || path.starts_with(&format!("{prefix}/")),
        None => pattern == path,
    }
}

/// Direct-caller allowlist check: every edge landing on a declared guard's
/// `symbol` must originate from a node whose moniker is in that guard's
/// `allowed_callers`, or it's a violation. Deliberately *direct* edges
/// only — no transitive "reachable through some chain that eventually
/// passes a guard" reasoning, which is exactly the ambiguity this file's
/// own module doc comment explains was never resolved. A declared
/// `symbol` that doesn't match any indexed node is silently inert — same
/// "nothing configured for this" precedent `weave policy lint` and
/// `weave check-contracts` already use for an absent/empty config.
fn required_guard_violations(
    nodes: &[Node],
    edges: &[Edge],
    guards: &[RequiredGuardSpec],
) -> Vec<Finding> {
    let moniker_of = |n: &Node| weave_graph_parse::moniker::build(&n.path, &n.symbol);
    let mut findings = Vec::new();
    for guard in guards {
        let Some(protected) = nodes.iter().find(|n| moniker_of(n) == guard.symbol) else {
            continue;
        };
        for caller in edges
            .iter()
            .filter(|e| e.target_id == protected.id)
            .filter_map(|e| nodes.iter().find(|n| n.id == e.source_id))
        {
            let caller_moniker = moniker_of(caller);
            if !guard.allowed_callers.contains(&caller_moniker) {
                findings.push(Finding {
                    check: "required_guards",
                    file: caller.path.clone(),
                    message: format!(
                        "{caller_moniker} calls guarded symbol {} but isn't in its allowed_callers list",
                        guard.symbol
                    ),
                });
            }
        }
    }
    findings
}

#[cfg(feature = "policy-lint")]
mod config_file {
    use serde::Deserialize;

    fn default_true() -> bool {
        true
    }

    #[derive(Deserialize, Default)]
    pub(super) struct ContractsFile {
        #[serde(default)]
        pub(super) submodules: SubmodulesSection,
        #[serde(default)]
        pub(super) ai: AiSection,
        #[serde(default)]
        pub(super) required_guards: Vec<super::RequiredGuardSpec>,
    }

    #[derive(Deserialize)]
    pub(super) struct SubmodulesSection {
        #[serde(default = "default_true")]
        pub(super) enforce_visibility: bool,
        #[serde(default = "default_true")]
        pub(super) reject_dirty_working_tree: bool,
        #[serde(default = "default_true")]
        pub(super) qualify_changed_commits: bool,
    }

    impl Default for SubmodulesSection {
        fn default() -> Self {
            Self {
                enforce_visibility: true,
                reject_dirty_working_tree: true,
                qualify_changed_commits: true,
            }
        }
    }

    #[derive(Deserialize, Default)]
    pub(super) struct AiSection {
        #[serde(default)]
        pub(super) phantom_symbols: PhantomSymbolsSection,
        #[serde(default)]
        pub(super) invariants: AiInvariantsSection,
    }

    #[derive(Deserialize)]
    pub(super) struct AiInvariantsSection {
        #[serde(default = "default_true")]
        pub(super) enforce_secret_patterns: bool,
        #[serde(default = "default_true")]
        pub(super) enforce_unsafe_surface: bool,
        #[serde(default = "default_true")]
        pub(super) enforce_suppression_citations: bool,
        #[serde(default)]
        pub(super) exempt_globs: Vec<String>,
    }

    impl Default for AiInvariantsSection {
        fn default() -> Self {
            Self {
                enforce_secret_patterns: true,
                enforce_unsafe_surface: true,
                enforce_suppression_citations: true,
                exempt_globs: Vec::new(),
            }
        }
    }

    #[derive(Deserialize)]
    pub(super) struct PhantomSymbolsSection {
        #[serde(default = "default_true")]
        pub(super) reject_unresolved: bool,
        #[serde(default)]
        pub(super) exempt_globs: Vec<String>,
    }

    impl Default for PhantomSymbolsSection {
        fn default() -> Self {
            Self {
                reject_unresolved: true,
                exempt_globs: Vec::new(),
            }
        }
    }
}

/// Loads `.weave/contracts.yml` into a [`VerifyConfig`]. A missing file is
/// [`VerifyConfig::default`] (every check on) — not an error, matching
/// `.weave/policy.yaml`'s own "absent means nothing declared" convention.
/// A malformed file is a hard error: refuse loudly rather than verify
/// against a config that doesn't say what its author thought it did (same
/// rule `policy::load_rules` already applies to `.weave/policy.yaml`).
/// Without the `policy-lint` feature (this file's only YAML dependency),
/// an existing `contracts.yml` is silently not read — every check just
/// runs at its default, most-verifying setting, never a build error.
pub(crate) fn load_config(root: &Path) -> Result<VerifyConfig, String> {
    let path = root.join(CONTRACTS_FILE);
    let Ok(raw) = std::fs::read_to_string(&path) else {
        return Ok(VerifyConfig::default());
    };
    #[cfg(feature = "policy-lint")]
    {
        let file: config_file::ContractsFile = serde_yaml::from_str(&raw)
            .map_err(|e| format!("{}: invalid YAML: {e}", path.display()))?;
        Ok(VerifyConfig {
            enforce_submodule_visibility: file.submodules.enforce_visibility,
            reject_dirty_working_tree: file.submodules.reject_dirty_working_tree,
            qualify_changed_commits: file.submodules.qualify_changed_commits,
            reject_unresolved_phantom_symbols: file.ai.phantom_symbols.reject_unresolved,
            phantom_symbol_exempt_globs: file.ai.phantom_symbols.exempt_globs,
            required_guards: file.required_guards,
            enforce_secret_patterns: file.ai.invariants.enforce_secret_patterns,
            enforce_unsafe_surface: file.ai.invariants.enforce_unsafe_surface,
            enforce_suppression_citations: file.ai.invariants.enforce_suppression_citations,
            ai_invariant_exempt_globs: file.ai.invariants.exempt_globs,
        })
    }
    #[cfg(not(feature = "policy-lint"))]
    {
        let _ = raw;
        Ok(VerifyConfig::default())
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum VerifyStatus {
    Pass,
    Fail,
    Incomplete,
}

impl VerifyStatus {
    pub(crate) fn exit_code(self) -> i32 {
        match self {
            VerifyStatus::Pass => 0,
            VerifyStatus::Fail => 1,
            VerifyStatus::Incomplete => 2,
        }
    }

    fn as_str(self) -> &'static str {
        match self {
            VerifyStatus::Pass => "pass",
            VerifyStatus::Fail => "fail",
            VerifyStatus::Incomplete => "incomplete",
        }
    }
}

#[derive(Debug, Clone)]
pub(crate) struct Finding {
    pub(crate) check: &'static str,
    pub(crate) file: String,
    pub(crate) message: String,
}

#[derive(Debug, Default)]
pub(crate) struct SubmoduleSummary {
    pub(crate) total: usize,
    pub(crate) unchanged: usize,
    pub(crate) changed: usize,
    pub(crate) dirty: usize,
}

pub(crate) struct VerifyReport {
    pub(crate) status: VerifyStatus,
    pub(crate) target_file: Option<String>,
    pub(crate) target_range: Option<(u32, u32)>,
    pub(crate) submodules: SubmoduleSummary,
    pub(crate) findings: Vec<Finding>,
    pub(crate) detected_languages: Vec<&'static str>,
    pub(crate) completed_checks: Vec<&'static str>,
    pub(crate) skipped_checks: Vec<(&'static str, &'static str)>,
}

impl VerifyReport {
    /// Serializes this verification report to JSON (`schema_version: 1`).
    pub(crate) fn to_json(&self) -> serde_json::Value {
        serde_json::json!({
            "schema_version": 1,
            "status": self.status.as_str(),
            "target": {
                "file": self.target_file,
                "range": self.target_range.map(|(a, b)| [a, b]),
            },
            "submodules": {
                "total": self.submodules.total,
                "unchanged": self.submodules.unchanged,
                "changed": self.submodules.changed,
                "dirty": self.submodules.dirty,
            },
            "findings": self.findings.iter().map(|f| serde_json::json!({
                "check": f.check,
                "file": f.file,
                "message": f.message,
            })).collect::<Vec<_>>(),
            "coverage": {
                "detected_languages": self.detected_languages,
                "completed_checks": self.completed_checks,
                "skipped_checks": self.skipped_checks.iter().map(|(name, reason)| serde_json::json!({
                    "check": name,
                    "reason": reason,
                })).collect::<Vec<_>>(),
            },
        })
    }

    pub(crate) fn print_text(&self) {
        let icon = match self.status {
            VerifyStatus::Pass => "✅",
            VerifyStatus::Fail => "❌",
            VerifyStatus::Incomplete => "⚠️",
        };
        println!("{icon} {}", self.status.as_str());
        if let Some(file) = &self.target_file {
            match self.target_range {
                Some((a, b)) => println!("  target: {file}:{a}-{b}"),
                None => println!("  target: {file}"),
            }
        }
        for finding in &self.findings {
            println!(
                "  [{}] {}: {}",
                finding.check, finding.file, finding.message
            );
        }
        if self.submodules.total > 0 {
            println!(
                "  submodules: {} total, {} unchanged, {} changed, {} dirty",
                self.submodules.total,
                self.submodules.unchanged,
                self.submodules.changed,
                self.submodules.dirty
            );
        }
        for (name, reason) in &self.skipped_checks {
            println!("  skipped [{name}]: {reason}");
        }
    }
}

fn language_name(path: &str) -> Option<&'static str> {
    Language::from_path(Path::new(path)).map(|l| match l {
        Language::Rust => "rust",
        Language::Python => "python",
        Language::Go => "go",
        Language::TypeScript | Language::Tsx => "typescript",
        Language::JavaScript => "javascript",
        Language::Java => "java",
        Language::C => "c",
        Language::Cpp => "cpp",
        // Reachable whenever any extended language's feature is on — every
        // zero-cost derived language rides one of these or `lang-extended`
        // itself, which turns all of them on too (P19.9).
        #[cfg(any(
            feature = "lang-bash",
            feature = "lang-csharp",
            feature = "lang-css",
            feature = "lang-dart",
            feature = "lang-elixir",
            feature = "lang-haskell",
            feature = "lang-html",
            feature = "lang-json",
            feature = "lang-kotlin",
            feature = "lang-lua",
            feature = "lang-php",
            feature = "lang-powershell",
            feature = "lang-properties",
            feature = "lang-r",
            feature = "lang-ruby",
            feature = "lang-scala",
            feature = "lang-sql",
            feature = "lang-swift",
            feature = "lang-toml",
            feature = "lang-yaml",
            feature = "lang-zig"
        ))]
        _ => "other",
    })
}

/// Names the Rust prelude and standard library bring into scope without an
/// explicit `use`. A type-free resolver cannot tell these from a phantom
/// call, and in a real Rust codebase they are the overwhelming majority of
/// "unresolved reference" noise (measured: `map`, `new`, `to_string`,
/// `iter`, `collect`, `unwrap` led a clean corpus's 6,625 unresolved rows)
/// — judged a non-issue here, not merely uncertain, since flagging every
/// occurrence of `Ok`/`Some`/`map` in ordinary code is not useful signal.
const RUST_STD_PRELUDE: &[&str] = &[
    "Arc",
    "Box",
    "BTreeMap",
    "BTreeSet",
    "Clone",
    "Cow",
    "Debug",
    "Default",
    "Display",
    "Eq",
    "Err",
    "Hash",
    "HashMap",
    "HashSet",
    "Mutex",
    "None",
    "Ok",
    "Option",
    "Ord",
    "PartialEq",
    "PartialOrd",
    "Path",
    "PathBuf",
    "Rc",
    "RefCell",
    "Result",
    "RwLock",
    "Some",
    "String",
    "Vec",
    "VecDeque",
    "Weak",
    "as_mut",
    "as_ref",
    "as_str",
    "assert",
    "assert_eq",
    "assert_ne",
    "clone",
    "collect",
    "contains",
    "contains_key",
    "debug_assert",
    "dedup",
    "default",
    "eprint",
    "eprintln",
    "extend",
    "filter",
    "format",
    "from",
    "get",
    "insert",
    "into",
    "into_iter",
    "is_empty",
    "iter",
    "iter_mut",
    "join",
    "len",
    "map",
    "matches",
    "new",
    "panic",
    "pop",
    "print",
    "println",
    "push",
    "remove",
    "replace",
    "rsplit_once",
    "sort",
    "sort_by",
    "sort_unstable",
    "split",
    "split_once",
    "starts_with",
    "ends_with",
    "to_owned",
    "to_string",
    "todo",
    "trim",
    "trim_end",
    "trim_start",
    "unimplemented",
    "unreachable",
    "unwrap",
    "vec",
    "write",
    "writeln",
];

/// Phantom-symbol check: every unresolved reference recorded for a target
/// file (`Storage::get_unresolved_refs_for_path`, `repo_id = "local"`
/// matching `weave index`'s own convention) is a call, instantiation, or
/// import the resolver could not match against the graph or submodules.
/// File-granularity, not line-granularity — the `unresolved_refs` table
/// records no line number, so a `--range` narrows *which files* are
/// checked, never which references within one file. For a Rust file,
/// `RUST_STD_PRELUDE` names are excluded as recognized non-issues, not
/// merely uncertain (see its own doc comment).
pub(crate) fn phantom_symbols(
    storage: &dyn Storage,
    target_paths: &[String],
) -> Result<Vec<Finding>, Box<dyn std::error::Error>> {
    let mut findings = Vec::new();
    for path in target_paths {
        for name in unresolved_names(storage, path)? {
            findings.push(Finding {
                check: "phantom_symbols",
                file: path.clone(),
                message: format!(
                    "unresolved reference to `{name}` — no matching symbol in the \
                     indexed graph or submodules"
                ),
            });
        }
    }
    Ok(findings)
}

/// Unresolved reference names recorded for one file, minus the Rust
/// prelude names. Not deduplicated: callers that group by file do that
/// themselves, and `weave verify` output stays as it was.
pub(crate) fn unresolved_names(
    storage: &dyn Storage,
    path: &str,
) -> Result<Vec<String>, Box<dyn std::error::Error>> {
    let is_rust = language_name(path) == Some("rust");
    let names = storage.get_unresolved_refs_for_path("local", path)?;
    Ok(names
        .into_iter()
        .filter(|name| !(is_rust && RUST_STD_PRELUDE.contains(&name.as_str())))
        .collect())
}

/// Languages whose build rejects an undefined name, so an unresolved
/// reference there means the resolver could not follow a call (a method,
/// a macro, a trait item), not that a symbol is missing.
#[cfg(feature = "pr-review")]
pub(crate) fn compiler_checked(path: &str) -> bool {
    matches!(
        language_name(path),
        Some("rust" | "go" | "java" | "c" | "cpp")
    )
}

/// Submodule encapsulation violations: any edge whose source lies outside
/// a submodule's path and whose target lies inside it, where the target
/// symbol fails that file's language `visibility_rule` — an external
/// caller reaching a symbol that isn't exported.
fn submodule_encapsulation_violations(
    nodes: &[weave_graph_core::Node],
    edges: &[weave_graph_core::Edge],
    submodules: &[Submodule],
    target_paths: Option<&[String]>,
) -> Vec<Finding> {
    let node_by_id: HashMap<_, _> = nodes.iter().map(|n| (n.id, n)).collect();
    let mut findings = Vec::new();
    for submodule in submodules {
        let prefix = format!("{}/", submodule.path.trim_end_matches('/'));
        for edge in edges {
            let Some(source) = node_by_id.get(&edge.source_id) else {
                continue;
            };
            let Some(target) = node_by_id.get(&edge.target_id) else {
                continue;
            };
            if let Some(paths) = target_paths
                && !paths.contains(&source.path)
            {
                continue;
            }
            if source.path.starts_with(&prefix) || !target.path.starts_with(&prefix) {
                continue;
            }
            let Some(language) = Language::from_path(Path::new(&target.path)) else {
                continue;
            };
            let rule = visibility_rule(language);
            if !rule(target.signature.trim(), short_name(&target.symbol)) {
                findings.push(Finding {
                    check: "submodule_boundaries",
                    file: source.path.clone(),
                    message: format!(
                        "`{}` calls `{}` in submodule `{}`, which is not exported",
                        source.symbol, target.symbol, submodule.path
                    ),
                });
            }
        }
    }
    findings
}

/// Stale submodule references: for every `Clean`/`Bumped` submodule with
/// recorded drift, a removed or signature-changed **in-scope** symbol
/// (`crate::contracts::submodule_drift`, the same consumer-scoped diff
/// `weave check-contracts --submodules` gates CI on) is a call site the
/// parent repo hasn't updated for the submodule's new revision.
fn stale_submodule_references(
    root: &Path,
    submodule: &Submodule,
) -> Result<Vec<Finding>, Box<dyn std::error::Error>> {
    let SubmoduleDrift::Drifted { in_scope, .. } =
        crate::contracts::submodule_drift(root, submodule)?
    else {
        return Ok(Vec::new());
    };
    let mut findings = Vec::new();
    for (symbol, _) in &in_scope.removed {
        findings.push(Finding {
            check: "stale_submodule_references",
            file: submodule.path.clone(),
            message: format!(
                "`{symbol}` was removed from submodule `{}` but is still called from the parent repo",
                submodule.path
            ),
        });
    }
    for (symbol, old, _new) in &in_scope.changed {
        findings.push(Finding {
            check: "stale_submodule_references",
            file: submodule.path.clone(),
            message: format!(
                "`{symbol}`'s signature changed in submodule `{}` (was `{}`) but the \
                 parent repo's call site wasn't verified against the new one",
                submodule.path, old.1
            ),
        });
    }
    Ok(findings)
}

/// Executes configured verification checks across `root` (or a single `--file`).
pub(crate) fn cmd_verify(
    root: &Path,
    file: Option<&str>,
    range: Option<(u32, u32)>,
    submodules_only: bool,
) -> Result<VerifyReport, Box<dyn std::error::Error>> {
    let config = load_config(root)?;
    let (storage, _) = crate::open_storage_for_read(root)?;
    let nodes = storage.all_nodes()?;
    let edges = storage.all_edges()?;

    let target_paths: Vec<String> = match file {
        Some(f) => vec![f.to_string()],
        None => {
            let mut paths: Vec<String> = nodes.iter().map(|n| n.path.clone()).collect();
            paths.sort();
            paths.dedup();
            paths
        }
    };
    let mut detected_languages: Vec<&'static str> = target_paths
        .iter()
        .filter_map(|p| language_name(p))
        .collect();
    detected_languages.sort_unstable();
    detected_languages.dedup();

    let mut findings = Vec::new();
    let mut completed = Vec::new();
    let mut skipped: Vec<(&'static str, &'static str)> = Vec::new();

    if submodules_only {
        skipped.push((
            "phantom_symbols",
            "--submodules restricts verification to submodule checks",
        ));
    } else if !config.reject_unresolved_phantom_symbols {
        skipped.push((
            "phantom_symbols",
            "disabled: .weave/contracts.yml ai.phantom_symbols.reject_unresolved = false",
        ));
    } else {
        let checked_paths: Vec<String> = target_paths
            .iter()
            .filter(|p| {
                !config
                    .phantom_symbol_exempt_globs
                    .iter()
                    .any(|glob| glob_matches(glob, p))
            })
            .cloned()
            .collect();
        findings.extend(phantom_symbols(&storage, &checked_paths)?);
        completed.push("phantom_symbols");
    }

    let submodules = git::discover_submodules(root);
    if submodules.is_empty() {
        skipped.push(("submodule_boundaries", "no Git submodules registered"));
        skipped.push(("stale_submodule_references", "no Git submodules registered"));
    } else {
        if config.enforce_submodule_visibility {
            let scope = file.map(|_| target_paths.as_slice());
            findings.extend(submodule_encapsulation_violations(
                &nodes,
                &edges,
                &submodules,
                scope,
            ));
            completed.push("submodule_boundaries");
        } else {
            skipped.push((
                "submodule_boundaries",
                "disabled: .weave/contracts.yml submodules.enforce_visibility = false",
            ));
        }
        completed.push("stale_submodule_references");
    }

    if config.required_guards.is_empty() {
        skipped.push((
            "required_guards",
            "no guards declared: .weave/contracts.yml has no required_guards entries \
             (or policy-lint isn't compiled in, this file's only YAML dependency)",
        ));
    } else {
        findings.extend(required_guard_violations(
            &nodes,
            &edges,
            &config.required_guards,
        ));
        completed.push("required_guards");
    }

    run_source_audit_checks(
        root,
        submodules_only,
        &target_paths,
        &config,
        &mut findings,
        &mut completed,
        &mut skipped,
    );

    let mut summary = SubmoduleSummary {
        total: submodules.len(),
        ..Default::default()
    };
    let mut incomplete = false;
    for submodule in &submodules {
        match git::submodule_state(root, submodule) {
            SubmoduleState::Dirty => {
                summary.dirty += 1;
                if config.reject_dirty_working_tree {
                    incomplete = true;
                }
            }
            SubmoduleState::Uninitialized => {
                incomplete = true;
            }
            SubmoduleState::Clean => {
                summary.unchanged += 1;
                if config.qualify_changed_commits {
                    findings.extend(stale_submodule_references(root, submodule)?);
                }
            }
            SubmoduleState::Bumped => {
                summary.changed += 1;
                if config.qualify_changed_commits {
                    findings.extend(stale_submodule_references(root, submodule)?);
                }
            }
        }
    }

    let status = if !findings.is_empty() {
        VerifyStatus::Fail
    } else if incomplete {
        VerifyStatus::Incomplete
    } else {
        VerifyStatus::Pass
    };

    Ok(VerifyReport {
        status,
        target_file: file.map(str::to_string),
        target_range: range,
        submodules: summary,
        findings,
        detected_languages,
        completed_checks: completed,
        skipped_checks: skipped,
    })
}

fn run_source_audit_checks(
    root: &Path,
    submodules_only: bool,
    target_paths: &[String],
    config: &VerifyConfig,
    findings: &mut Vec<Finding>,
    completed: &mut Vec<&'static str>,
    skipped: &mut Vec<(&'static str, &'static str)>,
) {
    if submodules_only {
        for name in [
            "secret_patterns",
            "unsafe_surface",
            "suppression_and_citations",
        ] {
            skipped.push((
                name,
                "--submodules restricts verification to submodule checks",
            ));
        }
        return;
    }

    let audited_paths: Vec<&String> = target_paths
        .iter()
        .filter(|p| {
            !config
                .ai_invariant_exempt_globs
                .iter()
                .any(|glob| glob_matches(glob, p))
        })
        .collect();

    if !config.enforce_secret_patterns {
        skipped.push((
            "secret_patterns",
            "disabled: ai.invariants.enforce_secret_patterns = false",
        ));
    } else {
        completed.push("secret_patterns");
    }
    if !config.enforce_unsafe_surface {
        skipped.push((
            "unsafe_surface",
            "disabled: ai.invariants.enforce_unsafe_surface = false",
        ));
    } else {
        completed.push("unsafe_surface");
    }
    if !config.enforce_suppression_citations {
        skipped.push((
            "suppression_and_citations",
            "disabled: ai.invariants.enforce_suppression_citations = false",
        ));
    } else {
        completed.push("suppression_and_citations");
    }

    for rel in audited_paths {
        let Ok(source) = std::fs::read_to_string(root.join(rel)) else {
            continue;
        };
        if config.enforce_secret_patterns {
            for hit in weave_graph_parse::audit::scan_secret_patterns(&source) {
                findings.push(Finding {
                    check: hit.check,
                    file: rel.clone(),
                    message: hit.message,
                });
            }
        }
        if config.enforce_unsafe_surface {
            for hit in weave_graph_parse::audit::scan_rust_unsafe_surface(&source, rel) {
                findings.push(Finding {
                    check: hit.check,
                    file: rel.clone(),
                    message: hit.message,
                });
            }
        }
        if config.enforce_suppression_citations {
            for hit in weave_graph_parse::audit::scan_suppression_and_citations(&source, rel) {
                findings.push(Finding {
                    check: hit.check,
                    file: rel.clone(),
                    message: hit.message,
                });
            }
        }
    }
}

#[cfg(test)]
mod tests;
