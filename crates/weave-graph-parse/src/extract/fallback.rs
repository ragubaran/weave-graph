//! Regex-only, zero-tree-sitter symbol extraction for file types with no
//! grammar wired (`docs/proposal-mi.md` P16.1). Best-effort line scan for
//! common declaration heads, same spirit as `query_vm`'s generic heuristic
//! extractor, just without an AST to drive it — never presented as
//! compiler-certain, consistent with this crate's existing heuristic paths.

use std::path::Path;
use std::sync::LazyLock;

use regex::Regex;

use crate::model::{ParsedFile, SymbolKind, WiringCard};
use crate::moniker;

static FUNCTION_RE: LazyLock<Option<Regex>> = LazyLock::new(|| {
    compiled(r"^\s*\(?\s*(?:func|function|def|fn|sub|defn|let rec)\s+([A-Za-z_][A-Za-z0-9_'!?-]*)")
});

static TYPE_RE: LazyLock<Option<Regex>> =
    LazyLock::new(|| compiled(r"^\s*(?:class|struct|module|type)\s+([A-Za-z_][A-Za-z0-9_']*)"));

fn compiled(pattern: &str) -> Option<Regex> {
    Regex::new(pattern).ok()
}

/// Extensions and bare filenames this fallback tier claims — a curated
/// allowlist, not a catch-all: markdown, data formats, and anything
/// already covered by `Language::from_path` stay outside it.
pub(crate) fn is_candidate(path: &Path) -> bool {
    if let Some(name) = path.file_name().and_then(|f| f.to_str())
        && matches!(name, "Makefile" | "Dockerfile" | "CMakeLists.txt")
    {
        return true;
    }
    matches!(
        path.extension().and_then(|e| e.to_str()),
        Some(
            "pl" | "pm"
                | "groovy"
                | "gradle"
                | "jl"
                | "fs"
                | "fsi"
                | "fsx"
                | "clj"
                | "cljs"
                | "ml"
                | "mli"
                | "asm"
                | "s"
                | "proto"
                | "graphql"
                | "gql"
        )
    )
}

pub(crate) fn extract(path: &Path, source: &str) -> Option<ParsedFile> {
    if !is_candidate(path) {
        return None;
    }
    let path_str = path.to_string_lossy();
    let mut file = ParsedFile::default();
    for (idx, line) in source.lines().enumerate() {
        let line_no = idx as u32 + 1;
        if let Some(name) = capture_name(&FUNCTION_RE, line) {
            push_symbol(
                &mut file,
                &path_str,
                name,
                SymbolKind::Function,
                line_no,
                line,
            );
        } else if let Some(name) = capture_name(&TYPE_RE, line) {
            push_symbol(
                &mut file,
                &path_str,
                name,
                SymbolKind::Struct,
                line_no,
                line,
            );
        }
    }
    Some(file)
}

fn capture_name<'a>(re: &'static LazyLock<Option<Regex>>, line: &'a str) -> Option<&'a str> {
    re.as_ref()?.captures(line)?.get(1).map(|m| m.as_str())
}

fn push_symbol(
    file: &mut ParsedFile,
    path: &str,
    name: &str,
    kind: SymbolKind,
    line_no: u32,
    line: &str,
) {
    file.symbols.push(WiringCard {
        moniker: moniker::build(path, name),
        symbol: name.to_string(),
        kind,
        line_start: line_no,
        line_end: line_no,
        signature: line.trim().to_string(),
    });
}

#[cfg(test)]
mod tests;
