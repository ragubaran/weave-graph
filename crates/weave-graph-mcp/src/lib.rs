#![deny(unsafe_code)]
//! MCP transport adapter and tool surface. Depends only on
//! `weave-graph-core`. All four tools are 100% deterministic — no LLM,
//! no network, regardless of which features are compiled in.

mod error;
mod explore;
mod file_api;
#[cfg(feature = "fts")]
mod find_all;
mod freshness;
mod handler;
#[cfg(feature = "hygiene")]
mod hygiene;
mod impact_radius;
mod imports;
#[cfg(feature = "notes")]
mod notes;
#[cfg(feature = "policy-lint")]
mod policy_lint;
pub mod protocol;
mod repo_map;
#[cfg(feature = "vector")]
mod search_semantic;
mod tools;
mod trace_calls;
mod transport;
mod verify;
mod working_tree;

pub use error::McpError;
pub use explore::weave_explore;
pub use file_api::weave_file_api;
#[cfg(feature = "fts")]
pub use find_all::weave_find_all;
pub use handler::McpHandler;
pub use impact_radius::weave_impact_radius;
pub use imports::{ImportsArgs, weave_imports};
#[cfg(feature = "policy-lint")]
pub use policy_lint::weave_policy_lint;
pub use protocol::{
    CallToolResult, JsonRpcError, JsonRpcRequest, JsonRpcResponse, TextContent, ToolDefinition,
};
pub use repo_map::weave_repo_map;
#[cfg(feature = "vector")]
pub use search_semantic::weave_search_semantic;
#[cfg(feature = "vector")]
pub use tools::SemanticSearchArgs;
pub use tools::{
    ExploreArgs, ExploreFocus, ExploreResult, FileApiArgs, FileApiResult, ImpactDirection,
    ImpactRadiusArgs, ImpactRadiusResult, RepoMapArgs, RepoMapResult, SymbolEntry, TraceCallsArgs,
    TraceCallsResult, WiringCard, WorkingTreeArgs, WorkingTreeResult, estimate_tokens,
};
#[cfg(feature = "fts")]
pub use tools::{FindAllArgs, FindAllResult};
pub use trace_calls::weave_trace_calls;
pub use transport::{HttpTransport, McpTransport, StdioTransport, validate_loopback_bind};
pub use verify::{VerifyArgs, weave_verify};
pub use working_tree::weave_working_tree_impact;
