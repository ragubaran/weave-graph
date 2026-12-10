// 3. First-party workspace crates
use weave_graph_core::Storage;
use weave_graph_core::hygiene::{HygieneAnalyzer, attach_enclosing_symbols};
#[cfg(feature = "rbac")]
use weave_graph_core::rbac::RbacGuard;
use weave_graph_parse::hygiene::AstHygieneAnalyzer;

use crate::protocol::CallToolResult;

#[cfg(feature = "rbac")]
pub(crate) type HygieneGuardRef<'a> = Option<&'a RbacGuard>;
#[cfg(not(feature = "rbac"))]
pub(crate) type HygieneGuardRef<'a> = Option<&'a ()>;

/// Evaluates code hygiene for a single file or inline source snippet,
/// attributing squiggles to indexed AST symbols while enforcing RBAC.
pub(crate) fn run_weave_hygiene(
    storage: &dyn Storage,
    path: &str,
    source: Option<&str>,
    threshold: f32,
    guard: HygieneGuardRef<'_>,
) -> CallToolResult {
    let nodes = match storage.all_nodes() {
        Ok(n) => n,
        Err(e) => return CallToolResult::err(format!("error: failed to load nodes: {e}")),
    };
    let file_nodes: Vec<_> = nodes.into_iter().filter(|n| n.path == path).collect();

    #[cfg(feature = "rbac")]
    if let Some(g) = guard
        && !file_nodes.is_empty()
        && file_nodes.iter().all(|n| !g.visible(n))
    {
        return CallToolResult::err(format!(
            "error: access denied for `{path}` under active RBAC scope"
        ));
    }
    #[cfg(not(feature = "rbac"))]
    let _ = guard;

    let owned_source;
    let src_text = match source {
        Some(s) => s,
        None => match std::fs::read_to_string(path) {
            Ok(s) => {
                owned_source = s;
                &owned_source
            }
            Err(e) => {
                return CallToolResult::err(format!("error: cannot read `{path}`: {e}"));
            }
        },
    };

    let analyzer = AstHygieneAnalyzer::default();
    let mut report = analyzer.analyze_source(path, src_text);
    attach_enclosing_symbols(&mut report, &file_nodes);

    let filtered: Vec<_> = report
        .squiggles
        .iter()
        .filter(|s| s.probability >= threshold)
        .collect();
    let mut lines = vec![format!(
        "{}: score={:.2} rl_hygiene={:.2} archetype={} squiggles={}",
        report.path,
        report.score,
        report.rl_hygiene,
        report.archetype.as_str(),
        filtered.len()
    )];
    for sq in filtered {
        let sym = sq.symbol_name.as_deref().unwrap_or("<file>");
        lines.push(format!(
            "  L{} [{} {:.2}] in {}: cols {}..{}",
            sq.line,
            sq.kind.as_str(),
            sq.probability,
            sym,
            sq.col_start,
            sq.col_end
        ));
    }
    CallToolResult::ok(lines.join("\n"))
}

#[cfg(test)]
mod tests {
    use super::*;
    use weave_graph_core::Node;
    use weave_graph_store_sqlite::SqliteStorage;

    #[test]
    fn weave_hygiene_attributes_squiggles_to_indexed_symbols() {
        let mut storage = SqliteStorage::open_in_memory().unwrap();
        storage
            .upsert_node(&Node {
                id: 0,
                repo_id: "local".into(),
                path: "src/app.ts".into(),
                symbol: "processData".into(),
                kind: "function".into(),
                line_start: 1,
                line_end: 12,
                signature: "function processData()".into(),
            })
            .unwrap();
        let src = "function processData() {\n  // Step 1: loop\n  try { if (a) { if (b) { if (c) { if (d) { } } } } } catch (e) {}\n}\n";
        let res = run_weave_hygiene(&storage, "src/app.ts", Some(src), 0.55, None);
        assert!(res.is_error.is_none(), "{:?}", res.is_error);
        let text = &res.content[0].text;
        assert!(text.contains("processData"), "{text}");
        assert!(text.contains("swallowed_error"), "{text}");
    }

    #[test]
    fn weave_hygiene_reads_from_disk_and_reports_missing_file() {
        let storage = SqliteStorage::open_in_memory().unwrap();
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("clean.rs");
        std::fs::write(&file, "pub fn ok() -> i32 { 1 }\n").unwrap();
        let path_str = file.to_string_lossy().into_owned();

        let ok_res = run_weave_hygiene(&storage, &path_str, None, 0.55, None);
        assert!(ok_res.is_error.is_none(), "{:?}", ok_res.is_error);
        assert!(ok_res.content[0].text.contains("score="));

        let missing = dir.path().join("missing.rs");
        let err_res = run_weave_hygiene(&storage, &missing.to_string_lossy(), None, 0.55, None);
        assert_eq!(err_res.is_error, Some(true));
        assert!(err_res.content[0].text.contains("cannot read"));
    }

    #[cfg(feature = "rbac")]
    #[test]
    fn weave_hygiene_denies_access_under_rbac_guard() {
        use weave_graph_core::rbac::{Identity, RbacGuard};

        let mut storage = SqliteStorage::open_in_memory().unwrap();
        storage
            .upsert_node(&Node {
                id: 0,
                repo_id: "local".into(),
                path: "secret/mod.rs".into(),
                symbol: "secret_fn".into(),
                kind: "function".into(),
                line_start: 1,
                line_end: 3,
                signature: "fn secret_fn()".into(),
            })
            .unwrap();
        let guard = RbacGuard::new(Identity::anonymous(), |_| false);
        let res = run_weave_hygiene(
            &storage,
            "secret/mod.rs",
            Some("fn secret_fn() {}"),
            0.55,
            Some(&guard),
        );
        assert_eq!(res.is_error, Some(true));
        assert!(res.content[0].text.contains("access denied"));
    }
}
