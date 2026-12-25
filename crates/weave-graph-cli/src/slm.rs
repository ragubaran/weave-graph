//! `slm` feature: local intent routing.
//! Subprocess-isolated inference ensures 0 MB idle-RSS budget by construction;
//! model translates intent into exact graph queries without authoring facts,
//! preserving deterministic execution invariants across all base paths.

use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::{Duration, Instant};

pub(crate) const TOOLS: [&str; 4] = ["callers", "callees", "impact", "path"];

/// Hard kill for an inference subprocess: ensures CLI never hangs
/// waiting on a stalled or runaway model process.
const ROUTE_DEADLINE: Duration = Duration::from_secs(120);
/// Generation (256 tokens) runs ~4x longer than routing (64 tokens) on
/// CPU-only hardware; reusing ROUTE_DEADLINE here timed out real runs.
const GENERATE_DEADLINE: Duration = Duration::from_secs(480);

/// One routed intent: the tool plus parameters. `second` is only set
/// for `path(a, b)`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct RoutedCall {
    pub(crate) tool: String,
    pub(crate) symbol: String,
    pub(crate) second: Option<String>,
}

impl RoutedCall {
    /// Exact query executed: shown to the user before execution so a
    /// routed call is never a black box.
    pub(crate) fn expression(&self) -> String {
        match &self.second {
            Some(b) => format!("{}({},{})", self.tool, self.symbol, b),
            None => format!("{}({})", self.tool, self.symbol),
        }
    }
}

#[derive(Debug)]
pub(crate) enum RouterError {
    /// No usable model (binary/model missing, spawn failed, timed out).
    /// The caller degrades to the deterministic router, never errors.
    Unavailable(String),
    /// The model produced unparseable or non-conforming output.
    Malformed(String),
}

impl std::fmt::Display for RouterError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            RouterError::Unavailable(m) => write!(f, "model unavailable: {m}"),
            RouterError::Malformed(m) => write!(f, "malformed router output: {m}"),
        }
    }
}

pub(crate) trait IntentRouter {
    /// Symbol table is injected to ground models on real names and
    /// enables fallback near-miss correction.
    fn route(&self, question: &str, symbols: &[String]) -> Result<RoutedCall, RouterError>;
    fn name(&self) -> &'static str;
}

pub(crate) struct ModelSpec {
    pub(crate) name: &'static str,
    pub(crate) url: &'static str,
    pub(crate) ram_mb: u32,
    pub(crate) role: &'static str,
}

/// Model spectrum. Checksums must be provided
/// explicitly via `--sha256` at pull time rather than hardcoded,
/// preventing silent upstream model substitution.
pub(crate) const MODEL_REGISTRY: [ModelSpec; 4] = [
    ModelSpec {
        name: "qwen2.5-coder-0.5b",
        url: "https://huggingface.co/Qwen/Qwen2.5-Coder-0.5B-Instruct-GGUF/resolve/main/qwen2.5-coder-0.5b-instruct-q4_k_m.gguf",
        ram_mb: 380,
        role: "Default. Tool routing only; runs anywhere.",
    },
    ModelSpec {
        name: "qwen2.5-coder-1.5b",
        url: "https://huggingface.co/Qwen/Qwen2.5-Coder-1.5B-Instruct-GGUF/resolve/main/qwen2.5-coder-1.5b-instruct-q4_k_m.gguf",
        ram_mb: 1100,
        role: "Better entity extraction from prose.",
    },
    ModelSpec {
        name: "llama-3.2-3b",
        url: "https://huggingface.co/meta-llama/Llama-3.2-3B-Instruct-GGUF/resolve/main/Llama-3.2-3B-Instruct-Q4_K_M.gguf",
        ram_mb: 2200,
        role: "Doc summarization, changelog prose. License-gated upstream.",
    },
    ModelSpec {
        name: "qwen2.5-coder-7b",
        url: "https://huggingface.co/Qwen/Qwen2.5-Coder-7B-Instruct-GGUF/resolve/main/qwen2.5-coder-7b-instruct-q4_k_m.gguf",
        ram_mb: 4500,
        role: "Deep local reasoning; opt-in only.",
    },
];

pub(crate) fn model_spec(name: &str) -> Option<&'static ModelSpec> {
    MODEL_REGISTRY.iter().find(|m| m.name == name)
}

/// Model cache path: checks `$XDG_CACHE_HOME` then `$HOME/.cache`,
/// avoiding CWD-relative path ambiguity.
pub(crate) fn models_dir() -> PathBuf {
    let base = std::env::var("XDG_CACHE_HOME")
        .map(PathBuf::from)
        .or_else(|_| std::env::var("HOME").map(|h| PathBuf::from(h).join(".cache")))
        .unwrap_or_else(|_| std::env::temp_dir());
    base.join("weave").join("models")
}

pub(crate) fn model_path(name: &str) -> PathBuf {
    models_dir().join(format!("{name}.gguf"))
}

/// Models are loaded lazily from disk; weights are never bundled or
/// automatically fetched at startup.
pub(crate) fn model_available(name: &str) -> bool {
    let path = model_path(name);
    path.is_file()
        && std::fs::metadata(&path)
            .map(|m| m.len() > 0)
            .unwrap_or(false)
}

pub(crate) fn sha256_file(path: &Path) -> Result<String, String> {
    use sha2::{Digest, Sha256};
    let bytes = std::fs::read(path).map_err(|e| format!("{}: {e}", path.display()))?;
    let mut hasher = Sha256::new();
    hasher.update(&bytes);
    Ok(format!("{:x}", hasher.finalize()))
}

/// Downloads via `curl` (the one subprocess use for network I/O — no
/// HTTP client is linked into any crate) to `<dest>.part`, verifies the
/// publisher checksum, then atomically renames into place. Refuses to
/// download at all without an expected checksum: unverified weights would
/// let a model swap silently, which this guards against.
pub(crate) fn pull_model(
    spec: &ModelSpec,
    expected_sha256: &str,
    dest: &Path,
) -> Result<(), String> {
    if expected_sha256.len() != 64 || !expected_sha256.chars().all(|c| c.is_ascii_hexdigit()) {
        return Err(format!(
            "--sha256 must be a 64-char hex digest, got {expected_sha256}"
        ));
    }
    if let Some(parent) = dest.parent() {
        std::fs::create_dir_all(parent).map_err(|e| format!("failed to create models dir: {e}"))?;
    }
    let partial = dest.with_extension("gguf.part");
    let output = Command::new("curl")
        .args(["-fL", "--retry", "3", "-o"])
        .arg(&partial)
        .arg(spec.url)
        .output()
        .map_err(|e| format!("curl spawn failed (is curl installed?): {e}"))?;
    if !output.status.success() {
        let _ = std::fs::remove_file(&partial);
        return Err(format!(
            "download failed ({}): {}",
            output.status,
            String::from_utf8_lossy(&output.stderr).trim()
        ));
    }
    let actual = sha256_file(&partial)?;
    if actual != expected_sha256.to_lowercase() {
        let _ = std::fs::remove_file(&partial);
        return Err(format!(
            "checksum mismatch: expected {expected_sha256}, downloaded {actual} — file removed"
        ));
    }
    std::fs::rename(&partial, dest).map_err(|e| format!("install failed: {e}"))
}

/// Deterministic fallback router: keyword mapping
/// and symbol near-miss correction. Fast, offline baseline that
/// `weave slm doctor` measures candidate models against.
pub(crate) struct FuzzyRouter;

impl IntentRouter for FuzzyRouter {
    fn name(&self) -> &'static str {
        "deterministic"
    }

    fn route(&self, question: &str, symbols: &[String]) -> Result<RoutedCall, RouterError> {
        let lower = question.to_lowercase();
        if let Some(call) = lower
            .contains("path")
            .then(|| path_call(question, symbols))
            .flatten()
        {
            return Ok(call);
        }
        let (tool, count) = if lower.contains("who calls")
            || lower.contains("callers")
            || lower.contains("who uses")
            || lower.contains("depends on")
        {
            ("callers", 1)
        } else if lower.contains("callees")
            || (lower.contains("what does") && lower.contains("call"))
        {
            ("callees", 1)
        } else if lower.contains("impact")
            || lower.contains("blast")
            || lower.contains("what breaks")
        {
            ("impact", 1)
        } else {
            ("callers", 1)
        };
        let mut picks = candidate_symbols(question)
            .into_iter()
            .filter_map(|token| ground(&token, symbols))
            .take(count);
        let symbol = picks.next().ok_or_else(|| {
            RouterError::Malformed("no symbol-like token in question".to_string())
        })?;
        let second = if count == 2 { picks.next() } else { None };
        Ok(RoutedCall {
            tool: tool.to_string(),
            symbol,
            second,
        })
    }
}

/// Path questions need endpoint *order* ("path from A to B" must route
/// as `path(a,b)`, not whichever name is longer), so they are parsed
/// positionally: the word after "from"/"between" is the source, the
/// word after "to"/"and" the target. Falls through to the generic
/// candidate heuristics when the shape doesn't match.
fn path_call(question: &str, symbols: &[String]) -> Option<RoutedCall> {
    let lower = question.to_lowercase();
    let from_idx = lower.find(" from ").map(|i| (i, 6));
    let between_idx = lower.find(" between ").map(|i| (i, 9));
    let (idx, skip) = match (from_idx, between_idx) {
        (Some(a), Some(b)) if a.0 < b.0 => a,
        (Some(_), Some(b)) => b,
        (Some(a), None) | (None, Some(a)) => a,
        (None, None) => return None,
    };
    let tail = &question[idx + skip..];
    let lower_tail = tail.to_lowercase();
    let (x_raw, y_raw) = match (
        lower_tail.find(" to ").map(|i| (i, 4)),
        lower_tail.find(" and ").map(|i| (i, 5)),
    ) {
        (Some(a), Some(b)) if a.0 < b.0 => (&tail[..a.0], &tail[a.0 + a.1..]),
        (Some(_), Some(b)) => (&tail[..b.0], &tail[b.0 + b.1..]),
        (Some(a), None) | (None, Some(a)) => (&tail[..a.0], &tail[a.0 + a.1..]),
        (None, None) => return None,
    };
    fn clean(s: &str) -> &str {
        s.trim()
            .trim_matches(|c: char| !c.is_alphanumeric() && c != '_')
    }
    let symbol = ground(clean(x_raw), symbols)?;
    let second = ground(clean(y_raw), symbols)?;
    Some(RoutedCall {
        tool: "path".to_string(),
        symbol,
        second: Some(second),
    })
}

/// Case-insensitive exact match first, then a unique substring match —
/// "jwt" resolving to `verifyJWTSession` is the near-miss correction
/// this enables. Ambiguous substrings stay unresolved rather than
/// guessed (the same fan-out discipline `ProjectIndex` uses).
fn ground(token: &str, symbols: &[String]) -> Option<String> {
    let lower = token.to_lowercase();
    if let Some(exact) = symbols.iter().find(|s| s.to_lowercase() == lower) {
        return Some(exact.clone());
    }
    let hits: Vec<&String> = symbols
        .iter()
        .filter(|s| s.to_lowercase().contains(&lower))
        .collect();
    if hits.len() == 1 {
        return Some(hits[0].clone());
    }
    None
}

fn backtick_token(question: &str) -> Option<String> {
    let start = question.find('`')? + 1;
    let end = question[start..].find('`')? + start;
    Some(question[start..end].to_string())
}

/// Backticked tokens win outright. Then identifier-looking tokens
/// (`_`, digits, internal capitals) ranked by length, then plain words
/// in question order — a plain word is what lets a lowercase near-miss
/// like "jwt" reach `ground` and correct against the symbol table.
fn candidate_symbols(question: &str) -> Vec<String> {
    let mut candidates: Vec<String> = Vec::new();
    let mut plain: Vec<String> = Vec::new();
    if let Some(token) = backtick_token(question) {
        candidates.push(token);
    }
    for token in question.split(|c: char| !c.is_alphanumeric() && c != '_' && c != '.') {
        let token = token.trim_matches(|c: char| !c.is_alphanumeric());
        if token.len() < 2 || is_stopword(token) {
            continue;
        }
        let token = token.to_string();
        let symbol_like = token.contains('_')
            || token.chars().any(|c| c.is_ascii_digit())
            || token[1..].chars().any(|c| c.is_uppercase());
        if symbol_like {
            candidates.push(token.to_string());
        } else {
            plain.push(token.to_string());
        }
    }
    candidates.sort_by_key(|t| std::cmp::Reverse(t.len()));
    candidates.extend(plain);
    candidates.dedup();
    candidates
}

fn is_stopword(token: &str) -> bool {
    matches!(
        token.to_lowercase().as_str(),
        "what"
            | "who"
            | "when"
            | "where"
            | "which"
            | "does"
            | "this"
            | "that"
            | "from"
            | "the"
            | "calls"
            | "call"
            | "path"
            | "impact"
            | "blast"
            | "radius"
            | "between"
            | "and"
    )
}

/// llama.cpp `llama-completion` implementation of the trait — the spec's
/// allowed subprocess boundary. `--temp 0` keeps generation
/// deterministic for a fixed model + prompt. `llama-cli` itself is a
/// chat TUI on current llama.cpp builds and never exits non-interactively;
/// `llama-completion -no-cnv` is the one-shot batch binary this needs.
pub(crate) struct LlamaCliRouter {
    pub(crate) llama_bin: String,
    pub(crate) model_path: PathBuf,
}

impl LlamaCliRouter {
    /// Binary resolution: `WEAVE_LLM_BIN` override, else `llama-completion`
    /// on PATH. Resolved at route time, never at startup.
    pub(crate) fn new(model_name: &str) -> Self {
        let llama_bin =
            std::env::var("WEAVE_LLM_BIN").unwrap_or_else(|_| "llama-completion".to_string());
        Self {
            llama_bin,
            model_path: model_path(model_name),
        }
    }
}

impl IntentRouter for LlamaCliRouter {
    fn name(&self) -> &'static str {
        "llama-completion"
    }

    fn route(&self, question: &str, symbols: &[String]) -> Result<RoutedCall, RouterError> {
        if !self.model_path.is_file() {
            return Err(RouterError::Unavailable(format!(
                "model file not found: {}",
                self.model_path.display()
            )));
        }
        let output = invoke_llama(
            &self.llama_bin,
            &self.model_path,
            &build_prompt(question, symbols),
            "64",
            ROUTE_DEADLINE,
        )?;
        parse_route(&output)
    }
}

/// Models P5.1's generative Q&A worker may run under for now — kept
/// separate from `MODEL_REGISTRY`'s full routing-model spectrum because
/// free-form prose generation (unlike tool-call routing) hasn't been
/// accuracy-gated past 2B parameters yet.
// ponytail: raise once a held-out prose-quality gate (like `weave vector
// doctor`'s) exists for the 3b/7b entries.
pub(crate) const GENERATION_MODEL_ALLOWLIST: [&str; 2] =
    ["qwen2.5-coder-0.5b", "qwen2.5-coder-1.5b"];

/// P5.1: free-form prose explanation of an already-masked, already-executed
/// deterministic result — never a fact source itself. Explicit-invocation-only
/// (`weave ask --generate`); never called from indexing, watch, or MCP.
pub(crate) fn generate_prose(model_name: &str, prompt: &str) -> Result<String, RouterError> {
    if !GENERATION_MODEL_ALLOWLIST.contains(&model_name) {
        return Err(RouterError::Unavailable(format!(
            "--generate is restricted to {} for now, got {model_name:?}",
            GENERATION_MODEL_ALLOWLIST.join(" or ")
        )));
    }
    let path = model_path(model_name);
    if !path.is_file() {
        return Err(RouterError::Unavailable(format!(
            "model file not found: {}",
            path.display()
        )));
    }
    let llama_bin =
        std::env::var("WEAVE_LLM_BIN").unwrap_or_else(|_| "llama-completion".to_string());
    generate_prose_with(&llama_bin, &path, prompt)
}

/// The testable core of [`generate_prose`]: everything past model
/// resolution, so a test can supply a fake binary/model path directly
/// instead of mutating process-wide env vars (which would race other
/// tests in this binary running in parallel).
fn generate_prose_with(
    llama_bin: &str,
    model_path: &Path,
    prompt: &str,
) -> Result<String, RouterError> {
    let output = invoke_llama(llama_bin, model_path, prompt, "256", GENERATE_DEADLINE)?;
    let trimmed = output.trim();
    if trimmed.is_empty() {
        return Err(RouterError::Malformed(
            "empty generation output".to_string(),
        ));
    }
    Ok(trimmed.to_string())
}

fn invoke_llama(
    llama_bin: &str,
    model_path: &Path,
    prompt: &str,
    n_tokens: &str,
    deadline: Duration,
) -> Result<String, RouterError> {
    let mut child = Command::new(llama_bin)
        .args(["-m"])
        .arg(model_path)
        .args([
            "-no-cnv",
            "-p",
            prompt,
            "-n",
            n_tokens,
            "--temp",
            "0",
            "--repeat-penalty",
            "1.3",
            "--no-display-prompt",
        ])
        .stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::piped())
        .stderr(std::process::Stdio::null())
        .spawn()
        .map_err(|e| RouterError::Unavailable(format!("{llama_bin}: {e}")))?;
    let started = Instant::now();
    loop {
        match child
            .try_wait()
            .map_err(|e| RouterError::Unavailable(e.to_string()))?
        {
            Some(status) if !status.success() => {
                return Err(RouterError::Unavailable(format!("exit status {status}")));
            }
            Some(_) => break,
            None if started.elapsed() > deadline => {
                let _ = child.kill();
                return Err(RouterError::Unavailable("inference timed out".to_string()));
            }
            None => std::thread::sleep(Duration::from_millis(20)),
        }
    }
    use std::io::Read;
    let mut out = String::new();
    child
        .stdout
        .take()
        .ok_or_else(|| RouterError::Unavailable("stdout closed".to_string()))?
        .read_to_string(&mut out)
        .map_err(|e| RouterError::Unavailable(e.to_string()))?;
    Ok(out)
}

fn build_prompt(question: &str, symbols: &[String]) -> String {
    let table = symbols
        .iter()
        .take(200)
        .cloned()
        .collect::<Vec<_>>()
        .join(", ");
    format!(
        "You route code-graph queries. Answer with EXACTLY one JSON object and nothing else: \
         {{\"tool\": \"callers|callees|impact|path\", \"symbol\": \"<name>\", \"second\": \"<name or null>\"}}. \
         Use \"path\" only for questions about a route between two symbols (then \"second\" is the \
         other symbol). Only use symbol names from this list: {table}\n\nQuestion: {question}"
    )
}

fn parse_route(output: &str) -> Result<RoutedCall, RouterError> {
    let start = output
        .find('{')
        .ok_or_else(|| RouterError::Malformed("no JSON object in output".to_string()))?;
    let end = output[start..]
        .rfind('}')
        .ok_or_else(|| RouterError::Malformed("unterminated JSON object".to_string()))?
        + start;
    let value: serde_json::Value = serde_json::from_str(&output[start..=end])
        .map_err(|e| RouterError::Malformed(e.to_string()))?;
    let tool = value["tool"]
        .as_str()
        .ok_or_else(|| RouterError::Malformed("missing tool".to_string()))?
        .to_string();
    if !TOOLS.contains(&tool.as_str()) {
        return Err(RouterError::Malformed(format!("unknown tool {tool}")));
    }
    let symbol = value["symbol"]
        .as_str()
        .ok_or_else(|| RouterError::Malformed("missing symbol".to_string()))?
        .to_string();
    let second = value["second"].as_str().map(str::to_string);
    Ok(RoutedCall {
        tool,
        symbol,
        second,
    })
}

/// Graceful degradation: selects
/// model router if weights exist, falling back to deterministic router.
pub(crate) fn select_router(model_name: &str) -> Box<dyn IntentRouter> {
    if model_available(model_name) {
        Box::new(LlamaCliRouter::new(model_name))
    } else {
        Box::new(FuzzyRouter)
    }
}

/// Held-out prompt: fixed question, expected tool,
/// symbol table, and expected exact symbol for automated accuracy checks.
pub(crate) struct HeldOutPrompt {
    pub(crate) question: &'static str,
    pub(crate) expected_tool: &'static str,
    pub(crate) symbol_table: &'static [&'static str],
    pub(crate) expected_symbol: &'static str,
}

/// The fixed held-out set. Every entry is routable by the deterministic
/// fallback (keyword + backtick/identifier discipline), so doctor's
/// PASS baseline is always reachable — the model router must match it.
pub(crate) const HELD_OUT: [HeldOutPrompt; 8] = [
    HeldOutPrompt {
        question: "who calls `helper`?",
        expected_tool: "callers",
        symbol_table: &["helper", "caller", "unrelated"],
        expected_symbol: "helper",
    },
    HeldOutPrompt {
        question: "what does parse_file call?",
        expected_tool: "callees",
        symbol_table: &["parse_file", "lexer", "report"],
        expected_symbol: "parse_file",
    },
    HeldOutPrompt {
        question: "what is the impact of changing session_manager?",
        expected_tool: "impact",
        symbol_table: &["session_manager", "routes", "docs"],
        expected_symbol: "session_manager",
    },
    HeldOutPrompt {
        question: "what breaks if I edit jwt_auth?",
        expected_tool: "impact",
        symbol_table: &["jwt_auth", "login", "docs"],
        expected_symbol: "jwt_auth",
    },
    HeldOutPrompt {
        question: "who uses request_id in the middleware?",
        expected_tool: "callers",
        symbol_table: &["request_id", "middleware", "handler"],
        expected_symbol: "request_id",
    },
    HeldOutPrompt {
        question: "shortest path from login to session_store",
        expected_tool: "path",
        symbol_table: &["login", "session_store", "cache"],
        expected_symbol: "login",
    },
    HeldOutPrompt {
        question: "what depends on `token_service`?",
        expected_tool: "callers",
        symbol_table: &["token_service", "auth", "docs"],
        expected_symbol: "token_service",
    },
    HeldOutPrompt {
        question: "path between event_bus and event_sink",
        expected_tool: "path",
        symbol_table: &["event_bus", "event_sink", "event_src"],
        expected_symbol: "event_bus",
    },
];

pub(crate) struct DoctorOutcome {
    pub(crate) tool_ok: usize,
    pub(crate) ground_ok: usize,
    pub(crate) route_ms: Vec<f64>,
    pub(crate) failures: Vec<String>,
    pub(crate) fallback_used: bool,
    pub(crate) router_name: &'static str,
}

impl DoctorOutcome {
    fn pct(ok: usize, total: usize) -> f64 {
        (ok as f64 / total as f64) * 100.0
    }

    /// Requires 100% pass rate
    /// across the held-out prompt suite to confirm grounding and selection.
    pub(crate) fn pass(&self) -> bool {
        self.failures.is_empty()
    }
}

fn percentile(mut values: Vec<f64>, p: f64) -> f64 {
    values.sort_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));
    let index = ((p / 100.0) * (values.len() as f64 - 1.0)).round() as usize;
    values.into_iter().nth(index).unwrap_or(0.0)
}

/// Runs the held-out set through `router`, routing each entry in
/// isolation (the fallback router has no cross-prompt state, so an
/// early failure cannot poison later entries).
pub(crate) fn run_doctor(router: &dyn IntentRouter) -> DoctorOutcome {
    let mut outcome = DoctorOutcome {
        tool_ok: 0,
        ground_ok: 0,
        route_ms: Vec::new(),
        failures: Vec::new(),
        fallback_used: false,
        router_name: router.name(),
    };
    for prompt in HELD_OUT.iter() {
        let started = Instant::now();
        let table: Vec<String> = prompt
            .symbol_table
            .iter()
            .map(|s| (*s).to_string())
            .collect();
        let result = router.route(prompt.question, &table);
        outcome
            .route_ms
            .push(started.elapsed().as_secs_f64() * 1000.0);
        match result {
            Ok(call) if call.tool == prompt.expected_tool => {
                outcome.tool_ok += 1;
                if call.symbol.to_lowercase() == prompt.expected_symbol.to_lowercase() {
                    outcome.ground_ok += 1;
                } else {
                    outcome.failures.push(format!(
                        "{}: symbol {} ≠ {}",
                        prompt.question, call.symbol, prompt.expected_symbol
                    ));
                }
            }
            Ok(call) => outcome.failures.push(format!(
                "{}: tool {} ≠ {}",
                prompt.question, call.tool, prompt.expected_tool
            )),
            Err(_) => {
                outcome.fallback_used = true;
                outcome
                    .failures
                    .push(format!("{}: routing failed entirely", prompt.question));
            }
        }
    }
    outcome
}

/// The `weave slm doctor` report, formatted to match the held-out check's output shape.
pub(crate) fn render_doctor(model: &str, outcome: &DoctorOutcome) -> String {
    let total = HELD_OUT.len();
    let ttft_p50 = percentile(outcome.route_ms.clone(), 50.0);
    let ttft_p95 = percentile(outcome.route_ms.clone(), 95.0);
    let tool_pct = DoctorOutcome::pct(outcome.tool_ok, total);
    let ground_pct = DoctorOutcome::pct(outcome.ground_ok, total);
    let mut out = format!(
        "router: {}\nmodel: {model}\ntool selection      {}/{} ({tool_pct:.0}% target > 95%)\nparam grounding     {}/{} ({ground_pct:.0}% target > 98%)\nTTFT p50            {ttft_p50:.1}ms (target < 100ms)\nTTFT p95            {ttft_p95:.1}ms\n",
        outcome.router_name, outcome.tool_ok, total, outcome.ground_ok, total
    );
    for failure in &outcome.failures {
        out.push_str(&format!("✗ {failure}\n"));
    }
    if outcome.fallback_used {
        out.push_str(
            "note: entries failed entirely — no graceful per-entry fallback exists inside doctor; \
                      rerun with the model router or the deterministic router\n",
        );
    }
    out.push_str(if outcome.pass() {
        "→ PASS"
    } else {
        "→ FAIL"
    });
    out
}

// Explicit path: when included by a bench target (`#[path]` include),
// a bare `mod tests` would resolve relative to the including file.
#[cfg(test)]
#[path = "slm/tests.rs"]
mod tests;
