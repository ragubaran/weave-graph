use std::path::Path;

use super::*;

#[test]
fn unrecognized_extension_is_not_a_candidate() {
    assert!(extract(Path::new("README.md"), "# hi").is_none());
    assert!(extract(Path::new("notes.txt"), "func foo() {}").is_none());
}

#[test]
fn perl_sub_declaration_extracts_a_function_symbol() {
    let source = "use strict;\nsub greet {\n    return 1;\n}\n";
    let file = extract(Path::new("a.pl"), source).unwrap();
    assert_eq!(file.symbols.len(), 1);
    assert_eq!(file.symbols[0].symbol, "greet");
    assert_eq!(file.symbols[0].kind, SymbolKind::Function);
    assert_eq!(file.symbols[0].line_start, 2);
}

#[test]
fn julia_function_declaration_extracts_a_function_symbol() {
    let source = "function area(radius)\n    return pi * radius^2\nend\n";
    let file = extract(Path::new("shapes.jl"), source).unwrap();
    assert_eq!(file.symbols.len(), 1);
    assert_eq!(file.symbols[0].symbol, "area");
}

#[test]
fn ocaml_let_rec_extracts_a_function_symbol() {
    let source = "let rec factorial n =\n  if n = 0 then 1 else n * factorial (n - 1)\n";
    let file = extract(Path::new("fact.ml"), source).unwrap();
    assert_eq!(file.symbols.len(), 1);
    assert_eq!(file.symbols[0].symbol, "factorial");
}

#[test]
fn module_and_struct_declarations_extract_as_type_symbols() {
    let source = "module Shapes = struct\n  type circle = { radius: float }\nend\n";
    let file = extract(Path::new("shapes.ml"), source).unwrap();
    let kinds: Vec<_> = file
        .symbols
        .iter()
        .map(|s| (s.symbol.as_str(), s.kind))
        .collect();
    assert!(kinds.contains(&("Shapes", SymbolKind::Struct)));
    assert!(kinds.contains(&("circle", SymbolKind::Struct)));
}

#[test]
fn bare_makefile_and_cmakelists_are_routed_by_filename_not_extension() {
    assert!(is_candidate(Path::new("Makefile")));
    assert!(is_candidate(Path::new("Dockerfile")));
    assert!(is_candidate(Path::new("CMakeLists.txt")));
    assert!(!is_candidate(Path::new("README.txt")));
}

#[test]
fn empty_source_in_a_candidate_file_still_returns_some_with_no_symbols() {
    let file = extract(Path::new("empty.pl"), "").unwrap();
    assert!(file.symbols.is_empty());
}
