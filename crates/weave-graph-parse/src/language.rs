use std::path::Path;

/// Language set: the original four (Rust, Python, JS, TS) plus the
/// widened set added later — Go, Java, C, C++, C#, Kotlin, Swift, Scala,
/// Zig, Ruby, PHP, Shell/Bash, PowerShell, Lua.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Language {
    Rust,
    Python,
    JavaScript,
    TypeScript,
    /// `.tsx` needs its own grammar (`LANGUAGE_TSX`, not `LANGUAGE_TYPESCRIPT`):
    /// tree-sitter-typescript ships two grammars because JSX's `<Tag>` and
    /// TypeScript's old-style `<Type>value` cast syntax are ambiguous, so one
    /// grammar can't parse both correctly. Shares the `ecma` extractor.
    Tsx,
    Go,
    Java,
    C,
    Cpp,
    #[cfg(feature = "lang-csharp")]
    CSharp,
    #[cfg(feature = "lang-kotlin")]
    Kotlin,
    #[cfg(feature = "lang-swift")]
    Swift,
    #[cfg(feature = "lang-scala")]
    Scala,
    #[cfg(feature = "lang-zig")]
    Zig,
    #[cfg(feature = "lang-ruby")]
    Ruby,
    #[cfg(feature = "lang-php")]
    Php,
    #[cfg(feature = "lang-bash")]
    Bash,
    #[cfg(feature = "lang-powershell")]
    PowerShell,
    #[cfg(feature = "lang-lua")]
    Lua,
    #[cfg(feature = "lang-yaml")]
    Yaml,
    #[cfg(feature = "lang-toml")]
    Toml,
    #[cfg(feature = "lang-json")]
    Json,
    #[cfg(feature = "lang-properties")]
    Properties,
    /// Any language with a grammar but no hand-written `extract/<lang>.rs`
    /// — routed through `query_vm`'s generic, kind-name-heuristic
    /// extractor instead of bespoke Rust per language.
    #[cfg(feature = "lang-elixir")]
    Elixir,
    #[cfg(feature = "lang-haskell")]
    Haskell,
    #[cfg(feature = "lang-dart")]
    Dart,
    #[cfg(feature = "lang-sql")]
    Sql,
    #[cfg(feature = "lang-html")]
    Html,
    #[cfg(feature = "lang-css")]
    Css,
    #[cfg(feature = "lang-r")]
    R,
    #[cfg(feature = "lang-extended")]
    ArkTs,
    #[cfg(feature = "lang-extended")]
    ObjC,
    #[cfg(feature = "lang-extended")]
    Metal,
    #[cfg(feature = "lang-extended")]
    Cuda,
    #[cfg(feature = "lang-html")]
    Svelte,
    #[cfg(feature = "lang-html")]
    Vue,
    #[cfg(feature = "lang-html")]
    Astro,
    #[cfg(feature = "lang-html")]
    Liquid,
    #[cfg(feature = "lang-lua")]
    Pascal,
    #[cfg(feature = "lang-lua")]
    Luau,
    #[cfg(feature = "lang-html")]
    Cfml,
    #[cfg(feature = "lang-bash")]
    Cobol,
    #[cfg(feature = "lang-csharp")]
    VisualBasic,
    #[cfg(feature = "lang-elixir")]
    Erlang,
    #[cfg(feature = "lang-extended")]
    Solidity,
    #[cfg(feature = "lang-ruby")]
    Terraform,
    #[cfg(feature = "lang-elixir")]
    Nix,
}

impl Language {
    pub fn from_path(path: &Path) -> Option<Self> {
        #[cfg(feature = "lang-properties")]
        if let Some(file_name) = path.file_name().and_then(|f| f.to_str())
            && file_name.starts_with(".env")
        {
            return Some(Language::Properties);
        }

        match path.extension()?.to_str()? {
            "rs" => Some(Language::Rust),
            "py" => Some(Language::Python),
            "js" | "jsx" | "mjs" | "cjs" => Some(Language::JavaScript),
            "ts" => Some(Language::TypeScript),
            "tsx" => Some(Language::Tsx),
            "go" => Some(Language::Go),
            "java" => Some(Language::Java),
            "c" | "h" => Some(Language::C),
            "cpp" | "cc" | "cxx" | "hpp" | "hh" | "hxx" => Some(Language::Cpp),
            #[cfg(feature = "lang-csharp")]
            "cs" => Some(Language::CSharp),
            #[cfg(feature = "lang-kotlin")]
            "kt" | "kts" => Some(Language::Kotlin),
            #[cfg(feature = "lang-swift")]
            "swift" => Some(Language::Swift),
            #[cfg(feature = "lang-scala")]
            "scala" | "sc" => Some(Language::Scala),
            #[cfg(feature = "lang-zig")]
            "zig" => Some(Language::Zig),
            #[cfg(feature = "lang-ruby")]
            "rb" => Some(Language::Ruby),
            #[cfg(feature = "lang-php")]
            "php" => Some(Language::Php),
            #[cfg(feature = "lang-bash")]
            "sh" | "bash" => Some(Language::Bash),
            #[cfg(feature = "lang-powershell")]
            "ps1" | "psm1" => Some(Language::PowerShell),
            #[cfg(feature = "lang-lua")]
            "lua" => Some(Language::Lua),
            #[cfg(feature = "lang-yaml")]
            "yaml" | "yml" => Some(Language::Yaml),
            #[cfg(feature = "lang-toml")]
            "toml" => Some(Language::Toml),
            #[cfg(feature = "lang-json")]
            "json" | "jsonc" => Some(Language::Json),
            #[cfg(feature = "lang-properties")]
            "properties" => Some(Language::Properties),
            #[cfg(feature = "lang-elixir")]
            "ex" | "exs" => Some(Language::Elixir),
            #[cfg(feature = "lang-haskell")]
            "hs" => Some(Language::Haskell),
            #[cfg(feature = "lang-dart")]
            "dart" => Some(Language::Dart),
            #[cfg(feature = "lang-sql")]
            "sql" => Some(Language::Sql),
            #[cfg(feature = "lang-html")]
            "html" | "htm" => Some(Language::Html),
            #[cfg(feature = "lang-css")]
            "css" => Some(Language::Css),
            #[cfg(feature = "lang-r")]
            "r" | "R" => Some(Language::R),
            #[cfg(feature = "lang-extended")]
            "ets" => Some(Language::ArkTs),
            #[cfg(feature = "lang-extended")]
            "m" | "mm" => Some(Language::ObjC),
            #[cfg(feature = "lang-extended")]
            "metal" => Some(Language::Metal),
            #[cfg(feature = "lang-extended")]
            "cu" | "cuh" => Some(Language::Cuda),
            #[cfg(feature = "lang-html")]
            "svelte" => Some(Language::Svelte),
            #[cfg(feature = "lang-html")]
            "vue" => Some(Language::Vue),
            #[cfg(feature = "lang-html")]
            "astro" => Some(Language::Astro),
            #[cfg(feature = "lang-html")]
            "liquid" => Some(Language::Liquid),
            #[cfg(feature = "lang-lua")]
            "pas" | "pp" => Some(Language::Pascal),
            #[cfg(feature = "lang-lua")]
            "luau" => Some(Language::Luau),
            #[cfg(feature = "lang-html")]
            "cfm" | "cfc" => Some(Language::Cfml),
            #[cfg(feature = "lang-bash")]
            "cbl" | "cob" => Some(Language::Cobol),
            #[cfg(feature = "lang-csharp")]
            "vb" => Some(Language::VisualBasic),
            #[cfg(feature = "lang-elixir")]
            "erl" | "hrl" => Some(Language::Erlang),
            #[cfg(feature = "lang-extended")]
            "sol" => Some(Language::Solidity),
            #[cfg(feature = "lang-ruby")]
            "tf" | "tofu" => Some(Language::Terraform),
            #[cfg(feature = "lang-elixir")]
            "nix" => Some(Language::Nix),
            _ => None,
        }
    }

    pub(crate) fn grammar(self) -> tree_sitter::Language {
        match self {
            Language::Rust => tree_sitter_rust::LANGUAGE.into(),
            Language::Python => tree_sitter_python::LANGUAGE.into(),
            Language::JavaScript => tree_sitter_javascript::LANGUAGE.into(),
            Language::TypeScript => tree_sitter_typescript::LANGUAGE_TYPESCRIPT.into(),
            Language::Tsx => tree_sitter_typescript::LANGUAGE_TSX.into(),
            Language::Go => tree_sitter_go::LANGUAGE.into(),
            Language::Java => tree_sitter_java::LANGUAGE.into(),
            Language::C => tree_sitter_c::LANGUAGE.into(),
            Language::Cpp => tree_sitter_cpp::LANGUAGE.into(),
            #[cfg(feature = "lang-csharp")]
            Language::CSharp => tree_sitter_c_sharp::LANGUAGE.into(),
            #[cfg(feature = "lang-kotlin")]
            Language::Kotlin => tree_sitter_kotlin_ng::LANGUAGE.into(),
            #[cfg(feature = "lang-swift")]
            Language::Swift => tree_sitter_swift::LANGUAGE.into(),
            #[cfg(feature = "lang-scala")]
            Language::Scala => tree_sitter_scala::LANGUAGE.into(),
            #[cfg(feature = "lang-zig")]
            Language::Zig => tree_sitter_zig::LANGUAGE.into(),
            #[cfg(feature = "lang-ruby")]
            Language::Ruby => tree_sitter_ruby::LANGUAGE.into(),
            #[cfg(feature = "lang-php")]
            Language::Php => tree_sitter_php::LANGUAGE_PHP.into(),
            #[cfg(feature = "lang-bash")]
            Language::Bash => tree_sitter_bash::LANGUAGE.into(),
            #[cfg(feature = "lang-powershell")]
            Language::PowerShell => tree_sitter_powershell::LANGUAGE.into(),
            #[cfg(feature = "lang-lua")]
            Language::Lua => tree_sitter_lua::LANGUAGE.into(),
            #[cfg(feature = "lang-yaml")]
            Language::Yaml => tree_sitter_yaml::LANGUAGE.into(),
            #[cfg(feature = "lang-toml")]
            Language::Toml => tree_sitter_toml_ng::LANGUAGE.into(),
            #[cfg(feature = "lang-json")]
            Language::Json => tree_sitter_json::LANGUAGE.into(),
            #[cfg(feature = "lang-properties")]
            Language::Properties => tree_sitter_properties::LANGUAGE.into(),
            #[cfg(feature = "lang-elixir")]
            Language::Elixir => tree_sitter_elixir::LANGUAGE.into(),
            #[cfg(feature = "lang-haskell")]
            Language::Haskell => tree_sitter_haskell::LANGUAGE.into(),
            #[cfg(feature = "lang-dart")]
            Language::Dart => tree_sitter_dart::LANGUAGE.into(),
            #[cfg(feature = "lang-sql")]
            Language::Sql => tree_sitter_sequel::LANGUAGE.into(),
            #[cfg(feature = "lang-html")]
            Language::Html => tree_sitter_html::LANGUAGE.into(),
            #[cfg(feature = "lang-css")]
            Language::Css => tree_sitter_css::LANGUAGE.into(),
            #[cfg(feature = "lang-r")]
            Language::R => tree_sitter_r::LANGUAGE.into(),
            #[cfg(feature = "lang-extended")]
            Language::ArkTs => tree_sitter_typescript::LANGUAGE_TYPESCRIPT.into(),
            #[cfg(feature = "lang-extended")]
            Language::ObjC => tree_sitter_cpp::LANGUAGE.into(),
            #[cfg(feature = "lang-extended")]
            Language::Metal => tree_sitter_cpp::LANGUAGE.into(),
            #[cfg(feature = "lang-extended")]
            Language::Cuda => tree_sitter_cpp::LANGUAGE.into(),
            #[cfg(feature = "lang-html")]
            Language::Svelte => tree_sitter_html::LANGUAGE.into(),
            #[cfg(feature = "lang-html")]
            Language::Vue => tree_sitter_html::LANGUAGE.into(),
            #[cfg(feature = "lang-html")]
            Language::Astro => tree_sitter_html::LANGUAGE.into(),
            #[cfg(feature = "lang-html")]
            Language::Liquid => tree_sitter_html::LANGUAGE.into(),
            #[cfg(feature = "lang-lua")]
            Language::Pascal => tree_sitter_lua::LANGUAGE.into(),
            #[cfg(feature = "lang-lua")]
            Language::Luau => tree_sitter_lua::LANGUAGE.into(),
            #[cfg(feature = "lang-html")]
            Language::Cfml => tree_sitter_html::LANGUAGE.into(),
            #[cfg(feature = "lang-bash")]
            Language::Cobol => tree_sitter_bash::LANGUAGE.into(),
            #[cfg(feature = "lang-csharp")]
            Language::VisualBasic => tree_sitter_c_sharp::LANGUAGE.into(),
            #[cfg(feature = "lang-elixir")]
            Language::Erlang => tree_sitter_elixir::LANGUAGE.into(),
            #[cfg(feature = "lang-extended")]
            Language::Solidity => tree_sitter_javascript::LANGUAGE.into(),
            #[cfg(feature = "lang-ruby")]
            Language::Terraform => tree_sitter_ruby::LANGUAGE.into(),
            #[cfg(feature = "lang-elixir")]
            Language::Nix => tree_sitter_elixir::LANGUAGE.into(),
        }
    }
}

#[cfg(test)]
mod tests;
