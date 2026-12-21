use super::*;

fn node(id: u32, symbol: &str, start: u32, end: u32) -> Node {
    Node {
        id,
        repo_id: "r".into(),
        path: "a.rs".into(),
        symbol: symbol.into(),
        kind: "function".into(),
        line_start: start,
        line_end: end,
        signature: String::new(),
    }
}

const TWO_FILE_DIFF: &str = "\
diff --git a/a.rs b/a.rs
--- a/a.rs
+++ b/a.rs
@@ -3 +3 @@ fn a()
-old
+new
@@ -10,2 +9,0 @@
-gone
-gone too
@@ -20,0 +19,3 @@
+one
+++ not a header
+@@ -1 +1 @@ not a header either
diff --git a/b.rs b/b.rs
--- a/b.rs
+++ b/b.rs
@@ -1,0 +1 @@
+first
\\ No newline at end of file
";

#[test]
fn new_side_reads_counts_deletions_and_multiple_files() {
    let hunks = parse_hunks(TWO_FILE_DIFF, Side::New);
    assert_eq!(hunks["a.rs"], vec![(3, 3), (9, 10), (19, 21)]);
    assert_eq!(hunks["b.rs"], vec![(1, 1)]);
    assert_eq!(hunks.len(), 2);
}

#[test]
fn old_side_reads_the_pre_edit_ranges() {
    let hunks = parse_hunks(TWO_FILE_DIFF, Side::Old);
    assert_eq!(hunks["a.rs"], vec![(3, 3), (10, 11), (20, 21)]);
    assert_eq!(hunks["b.rs"], vec![(1, 2)], "insertion anchors on the gap");
}

#[test]
fn new_side_skips_deleted_files_and_pure_renames() {
    let diff = "\
diff --git a/old.rs b/new.rs
similarity index 100%
rename from old.rs
rename to new.rs
diff --git a/dead.rs b/dead.rs
deleted file mode 100644
--- a/dead.rs
+++ /dev/null
@@ -1,2 +0,0 @@
-fn dead() {}
-fn dead2() {}
diff --git a/moved.rs b/moved2.rs
similarity index 90%
rename from moved.rs
rename to moved2.rs
--- a/moved.rs
+++ b/moved2.rs
@@ -1 +1 @@
-fn m() {}
+fn m() { 1 }
";
    let hunks = parse_hunks(diff, Side::New);
    assert!(!hunks.contains_key("new.rs"), "{hunks:?}");
    assert!(!hunks.contains_key("dead.rs"), "{hunks:?}");
    assert_eq!(hunks["moved2.rs"], vec![(1, 1)]);
}

#[test]
fn old_side_covers_a_deleted_file_and_skips_a_new_one() {
    let diff = "\
diff --git a/dead.rs b/dead.rs
deleted file mode 100644
--- a/dead.rs
+++ /dev/null
@@ -1,2 +0,0 @@
-fn dead() {}
-fn dead2() {}
diff --git a/fresh.rs b/fresh.rs
new file mode 100644
--- /dev/null
+++ b/fresh.rs
@@ -0,0 +1 @@
+fn fresh() {}
diff --git a/moved.rs b/moved2.rs
--- a/moved.rs
+++ b/moved2.rs
@@ -4 +4 @@
-x
+y
";
    let hunks = parse_hunks(diff, Side::Old);
    assert_eq!(hunks["dead.rs"], vec![(1, 2)], "every symbol is touched");
    assert!(!hunks.contains_key("fresh.rs"), "{hunks:?}");
    assert_eq!(hunks["moved.rs"], vec![(4, 4)], "keyed by the indexed path");
}

#[test]
fn malformed_headers_are_ignored() {
    let diff = "--- a/a.rs\n+++ b/a.rs\n@@ nonsense @@\n@@ -x +y @@\n";
    assert!(parse_hunks(diff, Side::New).is_empty());
    assert!(parse_hunks("", Side::Old).is_empty());
}

#[test]
fn innermost_overlap_drops_the_enclosing_symbol() {
    let class = node(1, "Class", 1, 30);
    let method = node(2, "Class.method", 5, 10);
    let other = node(3, "Class.other", 12, 20);
    let all = [&class, &method, &other];

    let inside_method = innermost_overlapping(&all, (6, 6));
    assert_eq!(inside_method.iter().map(|n| n.id).collect::<Vec<_>>(), [2]);

    let class_level = innermost_overlapping(&all, (25, 26));
    assert_eq!(class_level.iter().map(|n| n.id).collect::<Vec<_>>(), [1]);

    let spanning = innermost_overlapping(&all, (9, 13));
    let mut ids: Vec<u32> = spanning.iter().map(|n| n.id).collect();
    ids.sort();
    assert_eq!(ids, [2, 3]);

    assert!(innermost_overlapping(&all, (40, 41)).is_empty());
}

#[test]
fn touched_by_ranges_lists_each_symbol_once() {
    let a = node(1, "a", 1, 5);
    let b = node(2, "b", 7, 9);
    let touched = touched_by_ranges(&[&a, &b], &[(2, 2), (3, 4), (8, 8)]);
    assert_eq!(touched.iter().map(|n| n.id).collect::<Vec<_>>(), [1, 2]);
}

#[test]
fn test_paths_cover_rust_jvm_jest_and_rspec_layouts() {
    for path in [
        "tests/it.rs",
        "crates/x/tests/it.rs",
        "crates/x/src/blast/tests.rs",
        "src/test/java/FooTest.java",
        "web/__tests__/app.js",
        "web/app.spec.ts",
        "web/app.test.ts",
        "spec/user_spec.rb",
        "pkg/test_thing.py",
        "pkg/thing_test.go",
    ] {
        assert!(is_test_path(path), "{path}");
    }
    for path in [
        "src/main.rs",
        "src/latest.rs",
        "docs/contest.md",
        "src/attest/mod.rs",
    ] {
        assert!(!is_test_path(path), "{path}");
    }
}
