use tree_sitter::Node;

pub(crate) fn line_range(node: Node) -> (u32, u32) {
    (
        node.start_position().row as u32 + 1,
        node.end_position().row as u32 + 1,
    )
}

pub(crate) fn text<'a>(node: Node, source: &'a [u8]) -> &'a str {
    node.utf8_text(source).unwrap_or_default()
}

/// Declaration header up to `body` (or whole node if no body field),
/// collapsed to one line — the wiring card's `signature`. `line_start`/
/// `line_end` cover the full node separately, for slice-editing.
pub(crate) fn signature(node: Node, source: &[u8]) -> String {
    signature_spanning(node, node, source)
}

/// Same as `signature`, but the header text starts at `outer`'s own start
/// byte instead of `inner`'s. TS/JS's `export function foo() {}` parses as
/// an `export_statement` wrapping `function_declaration` — the `export`
/// keyword belongs to the outer node, never part of the inner node's own
/// byte range, so a plain `signature(inner, source)` silently drops it.
pub(crate) fn signature_spanning(outer: Node, inner: Node, source: &[u8]) -> String {
    let header_end = inner
        .child_by_field_name("body")
        .map(|b| b.start_byte())
        .unwrap_or(inner.end_byte());
    let raw = std::str::from_utf8(&source[outer.start_byte()..header_end]).unwrap_or_default();
    collapse_and_cap(raw)
}

/// A node with no `body` field spans to its own end — a JSON object/array
/// key spans to its value's end, so an unbounded signature let one data
/// file's key store its entire value (measured: 3,090,578 characters from
/// one `coverage.json` key, 94.5% of a real index's signature bytes).
const MAX_SIGNATURE_CHARS: usize = 2000;

fn cap_chars(s: &str, max: usize) -> String {
    if s.chars().count() <= max {
        return s.to_string();
    }
    let mut capped: String = s.chars().take(max).collect();
    capped.push('…');
    capped
}

fn collapse_and_cap(raw: &str) -> String {
    cap_chars(
        &raw.split_whitespace().collect::<Vec<_>>().join(" "),
        MAX_SIGNATURE_CHARS,
    )
}

/// First line of `node`'s text, trimmed and length-capped — the data-file
/// query-VM extractors' own signature convention (JSON, YAML, TOML,
/// properties), kept separate from `signature`'s whitespace-collapsing
/// header style since a data value's first line is already one line, and
/// a minified file (a committed `coverage.json`, measured) has no second
/// line to stop at without this cap. Its only callers are those four
/// `extract/query_vm.rs` functions, so it follows their features (P19.9).
#[cfg(any(
    feature = "lang-json",
    feature = "lang-yaml",
    feature = "lang-toml",
    feature = "lang-properties"
))]
pub(crate) fn first_line_capped(node: Node, source: &[u8]) -> String {
    cap_chars(
        text(node, source).lines().next().unwrap_or("").trim(),
        MAX_SIGNATURE_CHARS,
    )
}

/// Same as `signature`, but for grammars (Kotlin, PowerShell) whose body
/// child has no field name — found by node kind instead. Follows the
/// union of its two callers' own features (P19.9).
#[cfg(any(feature = "lang-kotlin", feature = "lang-powershell"))]
pub(crate) fn signature_by_body_kind(node: Node, source: &[u8], body_kind: &str) -> String {
    let mut cursor = node.walk();
    let header_end = node
        .children(&mut cursor)
        .find(|c| c.kind() == body_kind)
        .map(|b| b.start_byte())
        .unwrap_or(node.end_byte());
    let raw = std::str::from_utf8(&source[node.start_byte()..header_end]).unwrap_or_default();
    collapse_and_cap(raw)
}

/// The first child of `node` with kind `kind`, searched by kind since the
/// grammar gives it no field name.
pub(crate) fn child_by_kind<'a>(node: Node<'a>, kind: &str) -> Option<Node<'a>> {
    let mut cursor = node.walk();
    node.children(&mut cursor).find(|c| c.kind() == kind)
}

pub(crate) fn qualify(scope: &[String], name: &str) -> String {
    if scope.is_empty() {
        name.to_string()
    } else {
        format!("{}::{name}", scope.join("::"))
    }
}
