// 1. Standard library
use std::path::Path;

// 3. First-party workspace crates
use weave_graph_core::Storage;
use weave_graph_core::hygiene::{HygieneAnalyzer, HygieneReport, attach_enclosing_symbols};
use weave_graph_parse::hygiene::AstHygieneAnalyzer;

/// Runs AST + SimHash hygiene scoring on one `--file` or all indexed files.
pub(crate) fn cmd_hygiene(
    root: &Path,
    file: Option<&str>,
    threshold: f32,
    format: &str,
    fail_below: Option<f32>,
) -> Result<(), Box<dyn std::error::Error>> {
    let (storage, _db_path) = crate::open_storage_for_read(root)?;
    let nodes = storage.all_nodes()?;
    let mut paths: Vec<String> = match file {
        Some(f) => vec![f.to_string()],
        None => {
            let mut p: Vec<String> = nodes.iter().map(|n| n.path.clone()).collect();
            p.sort();
            p.dedup();
            p
        }
    };
    paths.retain(|p| !p.starts_with('.'));

    let analyzer = AstHygieneAnalyzer::default();
    let mut reports: Vec<HygieneReport> = Vec::new();
    for rel in paths {
        let Ok(source) = std::fs::read_to_string(root.join(&rel)) else {
            continue;
        };
        let mut report = analyzer.analyze_source(&rel, &source);
        attach_enclosing_symbols(&mut report, &nodes);
        report.squiggles.retain(|s| s.probability >= threshold);
        reports.push(report);
    }

    match format {
        "json" => {
            let out: Vec<serde_json::Value> = reports
                .iter()
                .map(|r| {
                    serde_json::json!({
                        "path": r.path,
                        "score": r.score,
                        "rl_hygiene": r.rl_hygiene,
                        "archetype": r.archetype.as_str(),
                        "subscores": {
                            "flatness": r.subscores.flatness,
                            "naming": r.subscores.naming,
                            "simplicity": r.subscores.simplicity,
                            "comments": r.subscores.comments,
                            "error_handling": r.subscores.error_handling,
                            "layout": r.subscores.layout,
                        },
                        "squiggles": r.squiggles.iter().map(|s| serde_json::json!({
                            "line": s.line,
                            "col_start": s.col_start,
                            "col_end": s.col_end,
                            "probability": s.probability,
                            "kind": s.kind.as_str(),
                            "symbol_name": s.symbol_name,
                        })).collect::<Vec<_>>(),
                    })
                })
                .collect();
            println!("{}", serde_json::to_string_pretty(&out)?);
        }
        "text" => {
            for r in &reports {
                println!(
                    "{}: score={:.2} rl_hygiene={:.2} archetype={} squiggles={}",
                    r.path,
                    r.score,
                    r.rl_hygiene,
                    r.archetype.as_str(),
                    r.squiggles.len()
                );
                for sq in &r.squiggles {
                    let sym = sq.symbol_name.as_deref().unwrap_or("<file>");
                    println!(
                        "  L{} [{} {:.2}] in {}",
                        sq.line,
                        sq.kind.as_str(),
                        sq.probability,
                        sym
                    );
                }
            }
        }
        other => return Err(format!("unknown --format `{other}` (expected text or json)").into()),
    }

    if let Some(min_score) = fail_below {
        let failing: Vec<String> = reports
            .iter()
            .filter(|r| r.score < min_score)
            .map(|r| format!("{} ({:.2} < {:.2})", r.path, r.score, min_score))
            .collect();
        if !failing.is_empty() {
            return Err(format!("hygiene score below threshold: {}", failing.join(", ")).into());
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cmd_hygiene_scores_indexed_files_and_enforces_fail_below() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        let weave_dir = root.join(".weave");
        std::fs::create_dir_all(&weave_dir).unwrap();
        let bad_file = root.join("bad.ts");
        std::fs::write(
            &bad_file,
            "function slop() {\n  // Step 1: x\n  try { if (a) { if (b) { if (c) { if (d) { } } } } } catch (e) {}\n}\n",
        )
        .unwrap();
        crate::index::full_reindex(root, &weave_dir, &weave_dir.join("graph.db"), &[bad_file])
            .unwrap();

        cmd_hygiene(root, Some("bad.ts"), 0.55, "json", None).unwrap();
        let err = cmd_hygiene(root, Some("bad.ts"), 0.55, "text", Some(0.99)).unwrap_err();
        assert!(
            err.to_string().contains("hygiene score below threshold"),
            "{err}"
        );
    }
}
