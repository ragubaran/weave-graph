/// Per-file wiring card: a symbol's signature and exact line range, cheap
/// enough for an AI agent to slice-edit from rather than ingesting the
/// whole file. `moniker` is this crate's cross-file key — see the
/// `moniker` module docs for what it deliberately is not.
#[derive(Debug, Clone, PartialEq)]
pub struct WiringCard {
    pub moniker: String,
    /// Dotted scope path, e.g. `Bar::baz` (Rust) or `Bar.baz` (Python/JS) —
    /// distinguishes same-named methods on different types within a file.
    pub symbol: String,
    pub kind: SymbolKind,
    pub line_start: u32,
    pub line_end: u32,
    pub signature: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum SymbolKind {
    Function,
    Method,
    Struct,
    Class,
    Interface,
    Impl,
    Constant,
    Enum,
    Trait,
    TypeAlias,
    Union,
    Macro,
    /// P10.8: a framework route declaration (e.g. a Flask
    /// `@app.route()` decorator) — not a code symbol itself, but its own
    /// indexed node so a `ROUTES_TO` edge has a real source to attach to.
    #[cfg(feature = "framework-routes")]
    Route,
}

impl SymbolKind {
    /// `nodes.kind` stays free-form TEXT in the schema — this is that text.
    pub fn as_str(self) -> &'static str {
        match self {
            SymbolKind::Function => "function",
            SymbolKind::Method => "method",
            SymbolKind::Struct => "struct",
            SymbolKind::Class => "class",
            SymbolKind::Interface => "interface",
            SymbolKind::Impl => "impl",
            SymbolKind::Constant => "constant",
            SymbolKind::Enum => "enum",
            SymbolKind::Trait => "trait",
            SymbolKind::TypeAlias => "type_alias",
            SymbolKind::Union => "union",
            SymbolKind::Macro => "macro",
            #[cfg(feature = "framework-routes")]
            SymbolKind::Route => "route",
        }
    }
}

/// A call site, not yet resolved to a target. `is_member_call`
/// distinguishes `foo()` from `x.foo()` — the latter can't resolve to a
/// single static target without type inference, so it always becomes
/// `CALLS_DYNAMIC` (see `resolve` module).
#[derive(Debug, Clone, PartialEq)]
pub struct RawCall {
    pub caller_moniker: String,
    pub callee_name: String,
    pub is_member_call: bool,
}

/// `IMPORTS`/`INHERITS`/`IMPLEMENTS`/`REFERENCES` structural edges.
/// `target_name` is the raw textual reference (an import path, a base
/// class, a trait, or a by-value symbol reference); these resolve the
/// same way `RawCall` does.
#[derive(Debug, Clone, PartialEq)]
pub struct RawStructuralEdge {
    pub source_moniker: String,
    pub target_name: String,
    pub kind: StructuralEdgeKind,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StructuralEdgeKind {
    Imports,
    Inherits,
    Implements,
    References,
    /// P10.8: a route declaration edge to its handler function.
    #[cfg(feature = "framework-routes")]
    Handles,
}

impl StructuralEdgeKind {
    pub fn as_str(self) -> &'static str {
        match self {
            StructuralEdgeKind::Imports => "IMPORTS",
            StructuralEdgeKind::Inherits => "INHERITS",
            StructuralEdgeKind::Implements => "IMPLEMENTS",
            StructuralEdgeKind::References => "REFERENCES",
            #[cfg(feature = "framework-routes")]
            StructuralEdgeKind::Handles => "ROUTES_TO",
        }
    }
}

/// Records an imported local symbol name and its source module specifier
/// so call resolution can avoid matching external-package calls to
/// unrelated local symbols of the same name.
#[derive(Debug, Clone, PartialEq)]
pub struct ImportedSymbol {
    pub local_name: String,
    pub module_path: String,
}

/// Everything extracted from one source file.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct ParsedFile {
    pub symbols: Vec<WiringCard>,
    pub calls: Vec<RawCall>,
    pub structural_edges: Vec<RawStructuralEdge>,
    pub imported_symbols: Vec<ImportedSymbol>,
}

#[cfg(test)]
mod tests;
