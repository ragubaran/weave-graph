#[cfg(feature = "lang-bash")]
mod bash;
mod c;
mod cpp;
#[cfg(feature = "lang-csharp")]
mod csharp;
#[cfg(feature = "lang-css")]
mod css;
#[cfg(feature = "lang-dart")]
mod dart;
mod ecma;
#[cfg(feature = "lang-elixir")]
mod elixir;
mod fallback;
mod go;
#[cfg(feature = "lang-html")]
mod html;
mod java;
#[cfg(feature = "lang-kotlin")]
mod kotlin;
#[cfg(feature = "lang-lua")]
mod lua;
#[cfg(feature = "lang-php")]
mod php;
#[cfg(feature = "lang-powershell")]
mod powershell;
mod python;
// Serves every language with no hand-written extractor: its own 4 data
// formats plus Haskell (query-VM-specific extraction), and every zero-cost
// derived language that rides one of the languages named here or another
// real language's grammar (P19.9) — kept in sync with `extract()`'s own
// catchall arm below, which is the only caller.
#[cfg(any(
    feature = "lang-yaml",
    feature = "lang-toml",
    feature = "lang-json",
    feature = "lang-properties",
    feature = "lang-haskell",
    feature = "lang-csharp",
    feature = "lang-lua",
    feature = "lang-bash",
    feature = "lang-elixir",
    feature = "lang-ruby"
))]
mod query_vm;
#[cfg(feature = "lang-r")]
mod r;
#[cfg(feature = "lang-ruby")]
mod ruby;
mod rust;
#[cfg(feature = "lang-scala")]
mod scala;
#[cfg(feature = "lang-sql")]
mod sql;
#[cfg(feature = "lang-swift")]
mod swift;
mod util;
#[cfg(feature = "lang-zig")]
mod zig;

use std::path::Path;

use tree_sitter::Node;

use crate::language::Language;
use crate::model::ParsedFile;

/// P16.1's long-tail fallback tier — `None` when `path` isn't on its
/// curated allowlist, `Some` (possibly with zero symbols) otherwise.
pub(crate) fn extract_fallback(path: &Path, source: &str) -> Option<ParsedFile> {
    fallback::extract(path, source)
}

pub(crate) fn extract(language: Language, root: Node, source: &[u8], path: &str) -> ParsedFile {
    match language {
        Language::Rust => rust::extract(root, source, path),
        Language::Python => python::extract(root, source, path),
        Language::JavaScript => ecma::extract(root, source, path, false),
        Language::TypeScript | Language::Tsx => ecma::extract(root, source, path, true),
        Language::Go => go::extract(root, source, path),
        Language::Java => java::extract(root, source, path),
        Language::C => c::extract(root, source, path),
        Language::Cpp => cpp::extract(root, source, path),
        // Each extended extractor is gated on its own language's feature
        // (P19.9): without it, that variant and its module don't exist, so
        // this arm compiles only when the feature does too. The two
        // core-riding groups (ArkTs; ObjC/Metal/Cuda) have no dependency of
        // their own and stay on the `lang-extended` umbrella.
        #[cfg(feature = "lang-extended")]
        Language::ArkTs => ecma::extract(root, source, path, true),
        #[cfg(feature = "lang-extended")]
        Language::ObjC | Language::Metal | Language::Cuda => cpp::extract(root, source, path),
        #[cfg(feature = "lang-csharp")]
        Language::CSharp => csharp::extract(root, source, path),
        #[cfg(feature = "lang-dart")]
        Language::Dart => dart::extract(root, source, path),
        #[cfg(feature = "lang-elixir")]
        Language::Elixir => elixir::extract(root, source, path),
        #[cfg(feature = "lang-kotlin")]
        Language::Kotlin => kotlin::extract(root, source, path),
        #[cfg(feature = "lang-swift")]
        Language::Swift => swift::extract(root, source, path),
        #[cfg(feature = "lang-scala")]
        Language::Scala => scala::extract(root, source, path),
        #[cfg(feature = "lang-zig")]
        Language::Zig => zig::extract(root, source, path),
        #[cfg(feature = "lang-ruby")]
        Language::Ruby => ruby::extract(root, source, path),
        #[cfg(feature = "lang-php")]
        Language::Php => php::extract(root, source, path),
        #[cfg(feature = "lang-bash")]
        Language::Bash => bash::extract(root, source, path),
        #[cfg(feature = "lang-powershell")]
        Language::PowerShell => powershell::extract(root, source, path),
        // `Luau` rides the Lua grammar (no dependency of its own), so it
        // shares `Lua`'s feature rather than the `lang-extended` umbrella.
        #[cfg(feature = "lang-lua")]
        Language::Lua | Language::Luau => lua::extract(root, source, path),
        #[cfg(feature = "lang-sql")]
        Language::Sql => sql::extract(root, source, path),
        // Svelte/Vue/Astro/Liquid/Cfml all ride the HTML grammar the same way.
        #[cfg(feature = "lang-html")]
        Language::Html
        | Language::Svelte
        | Language::Vue
        | Language::Astro
        | Language::Liquid
        | Language::Cfml => html::extract(root, source, path),
        #[cfg(feature = "lang-css")]
        Language::Css => css::extract(root, source, path),
        #[cfg(feature = "lang-r")]
        Language::R => r::extract(root, source, path),
        // Universal fallback: any other language runs through query_vm. Its
        // own 5 catchall-only real languages, plus every zero-cost derived
        // language not given an explicit arm above (VisualBasic/Pascal/
        // Cobol/Erlang/Solidity/Terraform/Nix, each riding one of the real
        // languages named here or the `lang-extended` umbrella) land here.
        #[cfg(any(
            feature = "lang-yaml",
            feature = "lang-toml",
            feature = "lang-json",
            feature = "lang-properties",
            feature = "lang-haskell",
            feature = "lang-csharp",
            feature = "lang-lua",
            feature = "lang-bash",
            feature = "lang-elixir",
            feature = "lang-ruby"
        ))]
        _ => query_vm::extract(language, root, source, path),
    }
}
