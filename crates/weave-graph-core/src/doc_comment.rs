//! Reads the comment block above a symbol out of source text. Pure string
//! scanning, shared by the FTS backfill and the MCP wiring cards.

/// Common single-line comment markers across the extracted languages: a
/// plain prefix scan, not per-language dispatch. Approximate by design:
/// wrong for a comment separated from its symbol by a blank line,
/// correct otherwise.
const COMMENT_MARKERS: &[&str] = &["///", "//!", "//", "#", "/*", "*", "--"];

/// Longest summary kept; the rest is cut with an ellipsis.
const SUMMARY_CHARS: usize = 160;

/// Byte offset where each line of `source` starts (the first is `0`).
pub fn line_starts(source: &str) -> Vec<usize> {
    std::iter::once(0)
        .chain(
            source
                .char_indices()
                .filter_map(|(index, ch)| (ch == '\n').then_some(index + ch.len_utf8())),
        )
        .collect()
}

fn nth_line<'a>(source: &'a str, line_starts: &[usize], idx: usize) -> Option<&'a str> {
    let start = *line_starts.get(idx)?;
    let end = line_starts.get(idx + 1).copied().unwrap_or(source.len());
    Some(source[start..end].trim_end_matches(['\n', '\r']))
}

/// The contiguous run of comment-marker lines directly above `line_start`
/// (1-indexed), oldest first, stopping at the first blank or other line.
fn comment_lines_above<'a>(
    source: &'a str,
    line_starts: &[usize],
    line_start: u32,
) -> Vec<&'a str> {
    let mut collected = Vec::new();
    let mut idx = line_start.saturating_sub(1) as usize;
    while idx > 0 {
        idx -= 1;
        let Some(line) = nth_line(source, line_starts, idx).map(str::trim) else {
            break;
        };
        if line.is_empty() || !COMMENT_MARKERS.iter().any(|m| line.starts_with(m)) {
            break;
        }
        collected.push(line);
    }
    collected.reverse();
    collected
}

/// The raw comment run above `line_start`, markers included, joined with
/// spaces. This is the text the FTS index stores.
pub fn doc_comment_above(source: &str, line_starts: &[usize], line_start: u32) -> String {
    comment_lines_above(source, line_starts, line_start).join(" ")
}

fn strip_markers(line: &str) -> &str {
    let mut text = line.trim();
    loop {
        let stripped = ["///", "//!", "//", "/**", "/*", "*/", "*", "--", "#"]
            .iter()
            .find_map(|marker| text.strip_prefix(marker))
            .map(str::trim_start);
        match stripped {
            Some(rest) => text = rest,
            None => return text.trim_end_matches("*/").trim(),
        }
    }
}

fn first_sentence(text: &str) -> &str {
    let end = [". ", "? ", "! "]
        .iter()
        .filter_map(|stop| text.find(stop).map(|at| at + 1))
        .min()
        .unwrap_or(text.len());
    text[..end].trim()
}

/// First sentence of the comment above `line_start`, with comment markers
/// and attribute lines (`#[derive(..)]`) removed. Empty when there is none.
pub fn doc_summary_above(source: &str, line_starts: &[usize], line_start: u32) -> String {
    let joined = comment_lines_above(source, line_starts, line_start)
        .into_iter()
        .filter(|line| !line.starts_with("#[") && !line.starts_with("#!"))
        .map(strip_markers)
        .filter(|text| !text.is_empty())
        .collect::<Vec<_>>()
        .join(" ");
    let sentence = first_sentence(&joined);
    let mut chars = sentence.chars();
    let head: String = chars.by_ref().take(SUMMARY_CHARS).collect();
    if chars.next().is_some() {
        format!("{head}…")
    } else {
        head
    }
}

#[cfg(test)]
mod tests;
