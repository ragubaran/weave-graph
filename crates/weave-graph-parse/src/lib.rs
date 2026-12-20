#![deny(unsafe_code)]
//! Tree-sitter AST extraction, wiring-card generation, and language
//! adapters. Depends only on `weave-graph-core`.

pub mod audit;
pub mod contract;
mod extract;
#[cfg(feature = "hygiene")]
pub mod hygiene;
mod language;
#[cfg(feature = "docs")]
pub mod markdown;
mod model;
pub mod moniker;
mod parser;
mod resolve;
pub mod scip;

pub use language::Language;
pub use model::{
    ImportedSymbol, ParsedFile, RawCall, RawStructuralEdge, StructuralEdgeKind, SymbolKind,
    WiringCard,
};
pub use parser::{EXTRACT_STACK_BYTES, ParseError, SourceParser, parse_file};
pub use resolve::{ProjectIndex, ResolutionKind, ResolvedEdge};
