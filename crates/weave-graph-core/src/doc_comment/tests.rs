use super::*;

fn summary(source: &str, line_start: u32) -> String {
    doc_summary_above(source, &line_starts(source), line_start)
}

#[test]
fn line_starts_marks_every_line_including_the_last() {
    assert_eq!(line_starts("a\nbb\nccc"), vec![0, 2, 5]);
    assert_eq!(line_starts("a\n"), vec![0, 2]);
    assert_eq!(line_starts(""), vec![0]);
}

#[test]
fn doc_comment_above_joins_the_raw_run_oldest_first() {
    let source = "fn before() {}\n\n/// First line.\n/// Second line.\nfn target() {}\n";
    let starts = line_starts(source);
    assert_eq!(
        doc_comment_above(source, &starts, 5),
        "/// First line. /// Second line."
    );
}

#[test]
fn a_blank_line_or_code_ends_the_run() {
    let source = "/// detached\n\nfn target() {}\n";
    assert_eq!(doc_comment_above(source, &line_starts(source), 3), "");
    let source = "let x = 1;\nfn target() {}\n";
    assert_eq!(doc_comment_above(source, &line_starts(source), 2), "");
    assert_eq!(doc_comment_above("fn only() {}\n", &[0, 13], 1), "");
}

#[test]
fn summary_strips_markers_and_stops_at_the_first_sentence() {
    let rust = "/// Adds two numbers. Overflows wrap.\n/// More detail.\nfn add() {}\n";
    assert_eq!(summary(rust, 3), "Adds two numbers.");

    let python_comment = "# Loads the config\n# from disk\ndef load(): pass\n";
    assert_eq!(summary(python_comment, 3), "Loads the config from disk");

    let block = "/**\n * Computes the hash.\n * Not stable.\n */\nint hash() {}\n";
    assert_eq!(summary(block, 5), "Computes the hash.");

    let sql = "-- Counts active users\nSELECT 1;\n";
    assert_eq!(summary(sql, 2), "Counts active users");
}

#[test]
fn summary_skips_attribute_lines_between_doc_and_item() {
    let source = "/// A point in space.\n#[derive(Debug)]\nstruct Point;\n";
    assert_eq!(summary(source, 3), "A point in space.");
}

#[test]
fn summary_is_empty_without_a_comment_and_capped_when_long() {
    assert_eq!(summary("fn bare() {}\n", 1), "");
    assert_eq!(summary("#[derive(Debug)]\nstruct S;\n", 2), "");

    let long = format!("/// {}\nfn f() {{}}\n", "word ".repeat(60).trim_end());
    let capped = summary(&long, 2);
    assert!(capped.ends_with('…'), "{capped}");
    assert_eq!(capped.chars().count(), SUMMARY_CHARS + 1);
}

#[test]
fn question_and_exclamation_end_a_sentence_too() {
    assert_eq!(
        summary("// Is it ready? Check later.\nfn f() {}\n", 2),
        "Is it ready?"
    );
    assert_eq!(summary("// Stop! Now.\nfn f() {}\n", 2), "Stop!");
}
