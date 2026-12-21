use super::*;
use crate::language::Language;
use crate::parser::SourceParser;

fn parse(language: Language, path: &str, source: &str) -> ParsedFile {
    SourceParser::new(language)
        .unwrap()
        .parse(path, source)
        .unwrap()
}

#[test]
fn same_file_call_resolves_exact_even_when_name_exists_elsewhere_too() {
    let a = parse(
        Language::Rust,
        "a.rs",
        "fn helper() {}\nfn caller() { helper(); }\n",
    );
    let b = parse(Language::Rust, "b.rs", "fn helper() {}\n");

    let mut index = ProjectIndex::new();
    index.add_file(&a);
    index.add_file(&b);

    let edges = index.resolve(&a);
    let calls_edges: Vec<_> = edges.0.iter().filter(|e| e.kind == "CALLS_EXACT").collect();
    assert_eq!(calls_edges.len(), 1);
    assert_eq!(
        calls_edges[0].target_moniker, "a.rs#helper",
        "must prefer the same-file helper, not b.rs's"
    );
}

#[test]
fn sibling_workspace_crate_import_resolves_not_external() {
    let core = parse(
        Language::Rust,
        "crates/weave-graph-core/src/changes.rs",
        "pub fn touched_by_ranges() {}\n",
    );
    let cli = parse(
        Language::Rust,
        "crates/weave-graph-cli/src/blast.rs",
        "use weave_graph_core::changes::touched_by_ranges;\n\
         fn report() { touched_by_ranges(); }\n",
    );

    let mut index = ProjectIndex::new();
    index.add_file(&core);
    index.add_file(&cli);

    let (edges, unresolved) = index.resolve(&cli);
    assert!(
        !unresolved.contains(&"touched_by_ranges".to_string()),
        "a `use` from a sibling workspace crate must not be treated as external: {unresolved:?}"
    );
    assert!(
        edges
            .iter()
            .any(|e| e.target_moniker == "crates/weave-graph-core/src/changes.rs#touched_by_ranges"),
        "the cross-crate call must produce an edge to the real target: {edges:?}"
    );
}

#[test]
fn unrelated_single_segment_import_still_blocked_as_external() {
    let cli = parse(
        Language::Rust,
        "crates/weave-graph-cli/src/blast.rs",
        "use serde::Deserialize;\nfn report() { Deserialize(); }\n",
    );

    let mut index = ProjectIndex::new();
    index.add_file(&cli);

    let (_, unresolved) = index.resolve(&cli);
    assert!(
        unresolved.contains(&"Deserialize".to_string()),
        "an import from a real external crate must still be treated as external: {unresolved:?}"
    );
}

#[test]
fn resolve_ids_preserves_edges_without_moniker_clones() {
    let file = parse(
        Language::Rust,
        "a.rs",
        "fn helper() {}\nfn caller() { helper(); }\n",
    );
    let mut index = ProjectIndex::new();
    index.add_file(&file);

    let (ids, unresolved) = index.resolve_ids(&file);
    assert!(unresolved.is_empty());
    assert_eq!(ids.len(), 1);
    assert_eq!(index.interner.resolve(ids[0].source_id), "a.rs#caller");
    assert_eq!(index.interner.resolve(ids[0].target_id), "a.rs#helper");
}

#[test]
fn method_call_is_always_dynamic_and_fans_out_to_every_candidate() {
    let src = "struct A; impl A { fn run(&self) { self.step(); } fn step(&self) {} }\nstruct B; impl B { fn step(&self) {} }\n";
    let a = parse(Language::Rust, "a.rs", src);

    let mut index = ProjectIndex::new();
    index.add_file(&a);

    let edges = index.resolve(&a);
    let mut targets: Vec<&str> = edges
        .0
        .iter()
        .filter(|e| e.kind == "CALLS_DYNAMIC")
        .map(|e| e.target_moniker.as_str())
        .collect();
    targets.sort_unstable();
    assert_eq!(
        targets,
        vec!["a.rs#A::step", "a.rs#B::step"],
        "an unresolvable-by-type method call must fan out to every same-named candidate, not guess one"
    );
}

#[test]
fn unresolvable_call_produces_no_edge() {
    let a = parse(
        Language::Rust,
        "a.rs",
        "fn caller() { external_lib_fn(); }\n",
    );
    let mut index = ProjectIndex::new();
    index.add_file(&a);

    assert!(index.resolve(&a).0.is_empty());
}

#[test]
fn implements_edge_resolves_to_the_trait_symbol() {
    let a = parse(
        Language::Rust,
        "a.rs",
        "trait Greet {}\nstruct Bar;\nimpl Greet for Bar {}\n",
    );
    let mut index = ProjectIndex::new();
    index.add_file(&a);

    let edges = index.resolve(&a);
    assert!(
        edges
            .0
            .iter()
            .any(|e| e.kind == "IMPLEMENTS" && e.target_moniker == "a.rs#Greet"),
        "impl Greet for Bar must resolve IMPLEMENTS to the indexed Greet trait symbol"
    );
}

#[test]
fn inherits_edge_resolves_when_the_base_class_is_indexed() {
    let a = parse(
        Language::Python,
        "a.py",
        "class Base:\n    pass\n\nclass Child(Base):\n    pass\n",
    );
    let mut index = ProjectIndex::new();
    index.add_file(&a);

    let edges = index.resolve(&a);
    assert!(
        edges
            .0
            .iter()
            .any(|e| e.kind == "INHERITS" && e.target_moniker == "a.py#Base")
    );
}

#[test]
fn plain_call_with_no_same_file_match_falls_back_to_the_unique_global_candidate() {
    let a = parse(Language::Rust, "a.rs", "fn caller() { shared_helper(); }\n");
    let b = parse(Language::Rust, "b.rs", "fn shared_helper() {}\n");
    let mut index = ProjectIndex::new();
    index.add_file(&a);
    index.add_file(&b);

    assert_eq!(
        index.resolve(&a).0,
        vec![ResolvedEdge {
            source_moniker: "a.rs#caller".into(),
            target_moniker: "b.rs#shared_helper".into(),
            kind: "CALLS_EXACT".into(),
            resolution_kind: ResolutionKind::UniqueGlobalExact,
            extractor: Some("rust".into()),
        }]
    );
}

#[test]
fn plain_call_ambiguous_across_other_files_fans_out_as_dynamic() {
    // Neither b.rs nor c.rs is the caller's own file, and both define
    // `shared_helper` — not same-file-unique, not globally-unique
    // either, so this can't be `CALLS_EXACT` without guessing.
    let a = parse(Language::Rust, "a.rs", "fn caller() { shared_helper(); }\n");
    let b = parse(Language::Rust, "b.rs", "fn shared_helper() {}\n");
    let c = parse(Language::Rust, "c.rs", "fn shared_helper() {}\n");
    let mut index = ProjectIndex::new();
    index.add_file(&a);
    index.add_file(&b);
    index.add_file(&c);

    let resolved = index.resolve(&a);
    let mut targets: Vec<&str> = resolved
        .0
        .iter()
        .map(|e| e.target_moniker.as_str())
        .collect();
    targets.sort_unstable();
    assert_eq!(targets, vec!["b.rs#shared_helper", "c.rs#shared_helper"]);
    assert!(resolved.0.iter().all(|e| e.kind == "CALLS_DYNAMIC"));
}

#[test]
fn resolve_cross_repo_falls_back_to_the_other_index_when_self_has_no_candidate() {
    // `helper` doesn't exist anywhere in repo A's own index — a plain
    // `resolve` would drop the call entirely. `resolve_cross_repo` retries
    // it against repo B's index instead of giving up.
    let a = parse(Language::Rust, "a.rs", "fn caller() { helper(); }\n");
    let b = parse(Language::Rust, "b.rs", "fn helper() {}\n");
    let mut index_a = ProjectIndex::new();
    index_a.add_file(&a);
    let mut index_b = ProjectIndex::new();
    index_b.add_file(&b);

    assert!(
        index_a.resolve(&a).0.is_empty(),
        "plain resolve must not find helper — it doesn't exist in repo A"
    );

    let cross = index_a.resolve_cross_repo(&a, &index_b);
    assert_eq!(
        cross,
        vec![ResolvedEdge {
            source_moniker: "a.rs#caller".into(),
            target_moniker: "b.rs#helper".into(),
            kind: "CALLS_EXACT".into(),
            resolution_kind: ResolutionKind::AmbiguousHeuristic,
            extractor: Some("rust".into()),
        }]
    );
}

#[test]
fn resolve_cross_repo_never_retries_a_reference_self_could_already_resolve() {
    // `helper` exists in BOTH repos — repo A's own copy must win, exactly
    // like `resolve` already prefers same-file/local matches. The
    // fallback index must never be consulted once `self` has a candidate.
    let a = parse(
        Language::Rust,
        "a.rs",
        "fn helper() {}\nfn caller() { helper(); }\n",
    );
    let b = parse(Language::Rust, "b.rs", "fn helper() {}\n");
    let mut index_a = ProjectIndex::new();
    index_a.add_file(&a);
    let mut index_b = ProjectIndex::new();
    index_b.add_file(&b);

    assert!(
        index_a.resolve_cross_repo(&a, &index_b).is_empty(),
        "self already resolves this — the fallback index must not add a second, wrong edge"
    );
}

#[test]
fn resolve_cross_repo_drops_a_reference_matching_neither_index() {
    let a = parse(Language::Rust, "a.rs", "fn caller() { ghost(); }\n");
    let b = parse(Language::Rust, "b.rs", "fn unrelated() {}\n");
    let mut index_a = ProjectIndex::new();
    index_a.add_file(&a);
    let mut index_b = ProjectIndex::new();
    index_b.add_file(&b);

    assert!(index_a.resolve_cross_repo(&a, &index_b).is_empty());
}

#[test]
fn resolve_cross_repo_resolves_a_structural_edge_against_the_fallback_index() {
    // `Animal` is never declared in repo A at all — a real cross-repo
    // INHERITS edge, the same shape federation needs for e.g. a subclass
    // in one repo extending a base class exported by another.
    let a = parse(
        Language::TypeScript,
        "a.ts",
        "class Dog extends Animal {}\n",
    );
    let b = parse(Language::TypeScript, "b.ts", "class Animal {}\n");
    let mut index_a = ProjectIndex::new();
    index_a.add_file(&a);
    let mut index_b = ProjectIndex::new();
    index_b.add_file(&b);

    assert!(
        index_a.resolve(&a).0.is_empty(),
        "Animal isn't in repo A's own index"
    );

    let cross = index_a.resolve_cross_repo(&a, &index_b);
    assert_eq!(
        cross,
        vec![ResolvedEdge {
            source_moniker: "a.ts#Dog".into(),
            target_moniker: "b.ts#Animal".into(),
            kind: "INHERITS".into(),
            resolution_kind: ResolutionKind::AmbiguousHeuristic,
            extractor: Some("typescript".into()),
        }]
    );
}

// --- P10.5: resolution_kind / extractor provenance ---

#[test]
fn same_file_match_is_tagged_same_file_exact_with_its_own_language() {
    let a = parse(
        Language::Rust,
        "a.rs",
        "fn helper() {}\nfn caller() { helper(); }\n",
    );
    let b = parse(Language::Rust, "b.rs", "fn helper() {}\n");
    let mut index = ProjectIndex::new();
    index.add_file(&a);
    index.add_file(&b);

    let edges = index.resolve(&a);
    let call = edges
        .0
        .iter()
        .find(|e| e.kind == "CALLS_EXACT")
        .expect("same-file helper must resolve");
    assert_eq!(call.resolution_kind, ResolutionKind::SameFileExact);
    assert_eq!(call.extractor.as_deref(), Some("rust"));
}

#[test]
fn c_same_file_call_is_tagged_same_file_exact_with_its_own_language() {
    let a = parse(
        Language::C,
        "a.c",
        "int helper(void) { return 0; }\nint caller(void) { return helper(); }\n",
    );
    let b = parse(Language::C, "b.c", "int helper(void) { return 1; }\n");
    let mut index = ProjectIndex::new();
    index.add_file(&a);
    index.add_file(&b);

    let edges = index.resolve(&a);
    let call = edges
        .0
        .iter()
        .find(|e| e.kind == "CALLS_EXACT")
        .expect("same-file helper must resolve");
    assert_eq!(call.resolution_kind, ResolutionKind::SameFileExact);
    assert_eq!(
        call.extractor.as_deref(),
        Some("c"),
        "C calls must flow through the same resolver as every other language"
    );
}

#[test]
fn dynamic_fan_out_is_tagged_ambiguous_heuristic() {
    let src = "struct A; impl A { fn run(&self) { self.step(); } fn step(&self) {} }\nstruct B; impl B { fn step(&self) {} }\n";
    let a = parse(Language::Rust, "a.rs", src);
    let mut index = ProjectIndex::new();
    index.add_file(&a);

    let edges = index.resolve(&a);
    let dynamic: Vec<_> = edges
        .0
        .iter()
        .filter(|e| e.kind == "CALLS_DYNAMIC")
        .collect();
    assert_eq!(dynamic.len(), 2);
    assert!(
        dynamic
            .iter()
            .all(|e| e.resolution_kind == ResolutionKind::AmbiguousHeuristic)
    );
}

#[test]
fn a_structural_edge_with_one_candidate_is_tagged_unique_global_exact() {
    let a = parse(
        Language::Python,
        "a.py",
        "class Base:\n    pass\n\nclass Child(Base):\n    pass\n",
    );
    let mut index = ProjectIndex::new();
    index.add_file(&a);

    let edges = index.resolve(&a);
    let inherits = edges
        .0
        .iter()
        .find(|e| e.kind == "INHERITS")
        .expect("Base must resolve");
    assert_eq!(inherits.resolution_kind, ResolutionKind::UniqueGlobalExact);
    assert_eq!(inherits.extractor.as_deref(), Some("python"));
}

#[test]
fn a_structural_edge_with_multiple_candidates_is_tagged_ambiguous_heuristic() {
    let a = parse(
        Language::Python,
        "a.py",
        "class Base:\n    pass\nclass Child(Base):\n    pass\n",
    );
    let b = parse(Language::Python, "b.py", "class Base:\n    pass\n");
    let c = parse(Language::Python, "c.py", "class Base:\n    pass\n");
    let mut index = ProjectIndex::new();
    index.add_file(&a);
    index.add_file(&b);
    index.add_file(&c);

    let edges = index.resolve(&a);
    let inherits: Vec<_> = edges.0.iter().filter(|e| e.kind == "INHERITS").collect();
    assert_eq!(
        inherits.len(),
        3,
        "all three same-named Base candidates must appear via overflow bucket"
    );
    assert!(
        inherits
            .iter()
            .all(|e| e.resolution_kind == ResolutionKind::AmbiguousHeuristic)
    );
}

#[test]
fn dynamic_call_fan_out_past_the_cap_is_unresolved_not_an_edge_per_candidate() {
    let mut index = ProjectIndex::new();
    let impls: Vec<ParsedFile> = (0..(MAX_HEURISTIC_CANDIDATES + 4))
        .map(|i| {
            parse(
                Language::Rust,
                &format!("s{i}.rs"),
                &format!("struct S{i};\nimpl S{i} {{ fn shared(&self) {{}} }}\n"),
            )
        })
        .collect();
    for f in &impls {
        index.add_file(f);
    }
    let caller = parse(
        Language::Rust,
        "caller.rs",
        "struct C; impl C { fn run(&self, x: &S0) { x.shared(); } }\n",
    );
    index.add_file(&caller);

    let (edges, unresolved) = index.resolve_ids(&caller);
    assert!(
        edges.is_empty(),
        "a short name past MAX_HEURISTIC_CANDIDATES must emit zero edges, not one per candidate"
    );
    assert_eq!(unresolved, vec!["shared".to_string()]);
}

#[test]
fn structural_edge_fan_out_past_the_cap_is_unresolved_not_an_edge_per_candidate() {
    let mut index = ProjectIndex::new();
    let bases: Vec<ParsedFile> = (0..(MAX_HEURISTIC_CANDIDATES + 4))
        .map(|i| {
            parse(
                Language::Python,
                &format!("b{i}.py"),
                "class Base:\n    pass\n",
            )
        })
        .collect();
    for f in &bases {
        index.add_file(f);
    }
    let child = parse(
        Language::Python,
        "child.py",
        "class Child(Base):\n    pass\n",
    );
    index.add_file(&child);

    let (edges, unresolved) = index.resolve_ids(&child);
    assert!(
        edges.is_empty(),
        "a target name past MAX_HEURISTIC_CANDIDATES must emit zero edges, not one per candidate"
    );
    assert_eq!(unresolved, vec!["Base".to_string()]);
}

#[test]
fn external_package_import_call_does_not_resolve_to_unrelated_local_function() {
    // External package imports record their module specifier so a call
    // through an imported name is not matched to an unrelated local symbol.
    let a = parse(
        Language::TypeScript,
        "a.ts",
        "import { helper } from 'external-pkg';\nfunction run() { helper(); }\n",
    );
    let b = parse(Language::TypeScript, "b.ts", "function helper() {}\n");
    let mut index = ProjectIndex::new();
    index.add_file(&a);
    index.add_file(&b);

    let (edges, unresolved) = index.resolve(&a);
    assert!(
        edges.is_empty(),
        "external package import must not resolve to unrelated local symbol: {edges:?}"
    );
    assert!(
        unresolved.contains(&"helper".to_string()),
        "expected unresolved to contain 'helper': {unresolved:?}"
    );
}

#[test]
fn relative_import_call_still_resolves_to_local_function() {
    let a = parse(
        Language::TypeScript,
        "a.ts",
        "import { helper } from './b';\nfunction run() { helper(); }\n",
    );
    let b = parse(
        Language::TypeScript,
        "b.ts",
        "export function helper() {}\n",
    );
    let mut index = ProjectIndex::new();
    index.add_file(&a);
    index.add_file(&b);

    assert_eq!(
        index.resolve(&a).0,
        vec![ResolvedEdge {
            source_moniker: "a.ts#run".into(),
            target_moniker: "b.ts#helper".into(),
            kind: "CALLS_EXACT".into(),
            resolution_kind: ResolutionKind::UniqueGlobalExact,
            extractor: Some("typescript".into()),
        }]
    );
}

// --- StringInterner: growth, collision probing, and round-trips ---

#[test]
fn intern_returns_a_stable_id_for_a_repeated_string() {
    let mut interner = StringInterner::default();
    let first = interner.intern("a.rs#helper");
    let second = interner.intern("a.rs#helper");
    assert_eq!(first, second);
    assert_eq!(interner.resolve(first), "a.rs#helper");
}

#[test]
fn get_id_returns_none_for_a_string_never_interned() {
    let mut interner = StringInterner::default();
    interner.intern("a.rs#helper");
    assert_eq!(interner.get_id("a.rs#other"), None);
}

#[test]
fn interning_enough_strings_to_force_several_bucket_resizes_round_trips_every_id() {
    // Starting at the default's empty bucket table and a deliberately tiny
    // `with_capacity`, intern far more strings than either fits without
    // growing — forces `reserve_buckets` to resize (and rehash every
    // existing entry) multiple times, and at this count some strings are
    // near-certain to collide on their initial probe slot before resizing,
    // exercising the linear-probing loop in both `find` and `intern`.
    let mut interner = StringInterner::with_capacity(2);
    let strings: Vec<String> = (0..5_000)
        .map(|i| format!("src/file_{}.rs#symbol_{i}", i / 10))
        .collect();

    let ids: Vec<u32> = strings.iter().map(|s| interner.intern(s)).collect();

    for (s, &id) in strings.iter().zip(&ids) {
        assert_eq!(interner.resolve(id), s.as_str());
        assert_eq!(interner.get_id(s), Some(id));
    }

    // Re-interning after growth must still return the original, stable ids.
    for (s, &id) in strings.iter().zip(&ids) {
        assert_eq!(interner.intern(s), id);
    }
}

#[test]
fn resolution_kind_as_str_matches_the_schema_free_form_values() {
    assert_eq!(ResolutionKind::SameFileExact.as_str(), "SAME_FILE_EXACT");
    assert_eq!(
        ResolutionKind::UniqueGlobalExact.as_str(),
        "UNIQUE_GLOBAL_EXACT"
    );
    assert_eq!(
        ResolutionKind::AmbiguousHeuristic.as_str(),
        weave_graph_core::AMBIGUOUS_HEURISTIC
    );
}
