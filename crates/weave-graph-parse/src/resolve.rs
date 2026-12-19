use std::path::Path;

use crate::Language;
use crate::model::ParsedFile;

/// How an edge's endpoints were resolved (P10.5) — the confidence
/// dimension `weave_graph_core::edge_confidence` classifies. Free-form
/// `&'static str` at the edge-kind layer already existed for `kind`
/// itself; this is the analogous "why" behind *that* classification,
/// not a second copy of it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ResolutionKind {
    /// A single candidate resolved within the caller's own file — the
    /// tightest, least ambiguous match this resolver can produce.
    SameFileExact,
    /// A single candidate anywhere in the whole indexed project.
    UniqueGlobalExact,
    /// Multiple same-named candidates existed; every one became its own
    /// edge (`CALLS_DYNAMIC`'s fan-out, or an unresolved structural
    /// reference with more than one same-named target) — an inherent
    /// ambiguity in the source, not a resolver shortcoming.
    AmbiguousHeuristic,
}

impl ResolutionKind {
    pub fn as_str(&self) -> &'static str {
        match self {
            Self::SameFileExact => "SAME_FILE_EXACT",
            Self::UniqueGlobalExact => "UNIQUE_GLOBAL_EXACT",
            Self::AmbiguousHeuristic => weave_graph_core::AMBIGUOUS_HEURISTIC,
        }
    }
}

/// A call or structural reference resolved to a concrete target symbol.
/// `kind` is one of the schema's free-form edge kinds:
/// `CALLS_EXACT`, `CALLS_DYNAMIC`, `IMPORTS`, `INHERITS`, `IMPLEMENTS`.
#[derive(Debug, Clone, PartialEq)]
pub struct ResolvedEdge {
    pub source_moniker: String,
    pub target_moniker: String,
    pub kind: String,
    pub resolution_kind: ResolutionKind,
    pub extractor: Option<String>,
}

/// ID-based edge result used by storage ingestion to avoid cloning monikers.
#[derive(Debug, Clone, PartialEq)]
pub struct ResolvedEdgeIds {
    pub source_id: u32,
    pub target_id: u32,
    pub kind: String,
    pub resolution_kind: ResolutionKind,
    pub extractor: Option<String>,
}

fn file_of(moniker: &str) -> &str {
    moniker.split('#').next().unwrap_or(moniker)
}

/// Which language backend produced an edge, derived from the source
/// symbol's own file — the same `Language::from_path` dispatch the
/// extractors themselves already run on, not a second guess. `None`
/// when the path has no recognized extension (matches
/// `weave-graph-cli::verify`'s own "unresolvable language" handling).
fn extractor_of(moniker: &str) -> Option<String> {
    Language::from_path(Path::new(file_of(moniker)))
        .map(|lang| format!("{lang:?}").to_ascii_lowercase())
}

use std::collections::hash_map::RandomState;
use std::hash::BuildHasher;

/// Sentinel marking an empty slot in `StringInterner::buckets`.
const EMPTY_SLOT: u32 = u32::MAX;

/// String interner for mapping monikers and symbol names to 32-bit integer
/// IDs. Core Invariant 4: strings live in one contiguous arena instead of
/// one heap allocation each — the prior `Vec<Rc<str>>` design measured at
/// ~155MB peak RSS for 500k symbols in isolation (one malloc + a 16-byte
/// `Rc` header per string), almost double the entire pipeline's 80MB
/// budget. This arena, keyed by an open-addressed `u32` hash table instead
/// of a `HashMap<Rc<str>, u32>`, measured ~52MB for the same workload.
///
/// `hasher` is a per-instance `RandomState` (the same type `std::HashMap`
/// uses by default), not `DefaultHasher`'s fixed keys — `weave index`
/// interns attacker-influenced strings (symbol/file names from whatever
/// repo it's pointed at), so a fixed, publicly-known hash would let a
/// crafted repo pick colliding names and turn every `intern` into an O(n)
/// probe chain instead of amortized O(1) (a classic hash-flooding DoS).
/// `RandomState::new()` seeds from OS randomness once per `StringInterner`,
/// same defense-in-depth property `HashMap::new()` already gets for free.
#[derive(Debug, Default, Clone)]
pub struct StringInterner {
    arena: String,
    /// `ends[id]` is `arena`'s byte offset one past string `id`; its start
    /// is `ends[id - 1]` (or 0 for id 0) — avoids a second offset array.
    ends: Vec<u32>,
    /// Open-addressed, linear-probed index into `ends`, power-of-two sized.
    /// Append-only interner, so slots are never cleared or tombstoned.
    buckets: Vec<u32>,
    hasher: RandomState,
}

impl StringInterner {
    /// Pre-sizes the arena and bucket table for a known symbol count —
    /// each symbol interns both its moniker and short name, so `capacity`
    /// should be roughly double the expected symbol count. The arena's
    /// byte capacity is a heuristic (average identifier length); getting it
    /// wrong costs a few extra reallocations, not correctness.
    pub fn with_capacity(capacity: usize) -> Self {
        let mut interner = Self {
            arena: String::with_capacity(capacity.saturating_mul(16)),
            ends: Vec::with_capacity(capacity),
            buckets: Vec::new(),
            hasher: RandomState::new(),
        };
        interner.reserve_buckets(capacity.max(1));
        interner
    }

    fn span(&self, id: u32) -> std::ops::Range<usize> {
        let end = self.ends[id as usize] as usize;
        let start = id
            .checked_sub(1)
            .map_or(0, |prev| self.ends[prev as usize] as usize);
        start..end
    }

    fn get(&self, id: u32) -> &str {
        &self.arena[self.span(id)]
    }

    fn hash_of(&self, s: &str) -> u64 {
        self.hasher.hash_one(s)
    }

    /// Grows and rehashes `buckets` so it can hold `additional` more
    /// strings at a load factor the probe sequence stays cheap at.
    fn reserve_buckets(&mut self, additional: usize) {
        let needed = (self.ends.len() + additional) * 10 / 7 + 1;
        if needed <= self.buckets.len() {
            return;
        }
        let new_len = needed.next_power_of_two().max(16);
        let mut new_buckets = vec![EMPTY_SLOT; new_len];
        let mask = new_len - 1;
        for id in 0..self.ends.len() as u32 {
            let hash = self.hash_of(self.get(id));
            let mut slot = hash as usize & mask;
            while new_buckets[slot] != EMPTY_SLOT {
                slot = (slot + 1) & mask;
            }
            new_buckets[slot] = id;
        }
        self.buckets = new_buckets;
    }

    fn find(&self, hash: u64, s: &str) -> Option<u32> {
        if self.buckets.is_empty() {
            return None;
        }
        let mask = self.buckets.len() - 1;
        let mut slot = hash as usize & mask;
        loop {
            let id = self.buckets[slot];
            if id == EMPTY_SLOT {
                return None;
            }
            if self.get(id) == s {
                return Some(id);
            }
            slot = (slot + 1) & mask;
        }
    }

    pub fn intern(&mut self, s: &str) -> u32 {
        let hash = self.hash_of(s);
        if let Some(id) = self.find(hash, s) {
            return id;
        }
        self.reserve_buckets(1);
        let id = self.ends.len() as u32;
        self.arena.push_str(s);
        self.ends.push(self.arena.len() as u32);
        let mask = self.buckets.len() - 1;
        let mut slot = hash as usize & mask;
        while self.buckets[slot] != EMPTY_SLOT {
            slot = (slot + 1) & mask;
        }
        self.buckets[slot] = id;
        id
    }

    pub fn get_id(&self, s: &str) -> Option<u32> {
        self.find(self.hash_of(s), s)
    }

    pub fn resolve(&self, id: u32) -> &str {
        self.get(id)
    }
}

/// Sentinel bit marking an overflow index in `ProjectIndex::first_candidate`.
const OVERFLOW_BIT: u32 = 1 << 31;

/// A short name with more same-named candidates than this is left
/// unresolved rather than fanned out to every candidate — ubiquitous
/// short names (`toString`, `get`, `String`) otherwise multiply edge
/// count by candidate count, observed exploding past 40-90M edges.
const MAX_HEURISTIC_CANDIDATES: usize = 16;

/// Project-wide symbol table used to turn raw per-file references into edges.
/// Uses uint32 string interning and inline single-candidate storage to stay
/// within the 80MB resource envelope.
#[derive(Debug, Default)]
pub struct ProjectIndex {
    interner: StringInterner,
    short_names: StringInterner,
    first_candidate: Vec<u32>,
    overflow: Vec<Vec<u32>>,
}

impl ProjectIndex {
    pub fn new() -> Self {
        Self::default()
    }

    /// Pre-sizes the interners and candidate table for a known total symbol
    /// count, avoiding unsized-growth allocations and per-symbol heap vectors.
    pub fn with_capacity(symbol_count: usize) -> Self {
        Self {
            interner: StringInterner::with_capacity(symbol_count),
            short_names: StringInterner::with_capacity(symbol_count),
            first_candidate: Vec::with_capacity(symbol_count),
            overflow: Vec::new(),
        }
    }

    pub fn add_file(&mut self, file: &ParsedFile) {
        for symbol in &file.symbols {
            let short_name = symbol.symbol.rsplit("::").next().unwrap_or(&symbol.symbol);
            self.add_symbol(&symbol.moniker, short_name);
        }
    }

    pub fn add_symbol(&mut self, moniker: &str, short_name: &str) -> u32 {
        let name_id = self.short_names.intern(short_name) as usize;
        let moniker_id = self.interner.intern(moniker);
        if name_id == self.first_candidate.len() {
            self.first_candidate.push(moniker_id);
        } else {
            let entry = self.first_candidate[name_id];
            if entry & OVERFLOW_BIT == 0 {
                let overflow_idx = self.overflow.len() as u32;
                self.overflow.push(vec![entry, moniker_id]);
                self.first_candidate[name_id] = OVERFLOW_BIT | overflow_idx;
            } else {
                self.overflow[(entry & !OVERFLOW_BIT) as usize].push(moniker_id);
            }
        }
        moniker_id
    }

    pub fn get_moniker_id(&self, moniker: &str) -> Option<u32> {
        self.interner.get_id(moniker)
    }

    fn candidates(&self, short_name: &str) -> &[u32] {
        let Some(name_id) = self.short_names.get_id(short_name) else {
            return &[];
        };
        let entry = &self.first_candidate[name_id as usize];
        if *entry & OVERFLOW_BIT == 0 {
            std::slice::from_ref(entry)
        } else {
            &self.overflow[(*entry & !OVERFLOW_BIT) as usize]
        }
    }

    fn resolve_one(
        &self,
        from_moniker: &str,
        short_name: &str,
        force_dynamic: bool,
    ) -> Vec<(String, &'static str, ResolutionKind)> {
        let candidates = self.candidates(short_name);
        if candidates.is_empty() {
            return Vec::new();
        }
        if !force_dynamic {
            let caller_file = file_of(from_moniker);
            let same_file: Vec<u32> = candidates
                .iter()
                .copied()
                .filter(|&m_id| file_of(self.interner.resolve(m_id)) == caller_file)
                .collect();
            if same_file.len() == 1 {
                return vec![(
                    self.interner.resolve(same_file[0]).to_string(),
                    "CALLS_EXACT",
                    ResolutionKind::SameFileExact,
                )];
            }
            if candidates.len() == 1 {
                return vec![(
                    self.interner.resolve(candidates[0]).to_string(),
                    "CALLS_EXACT",
                    ResolutionKind::UniqueGlobalExact,
                )];
            }
        }
        if candidates.len() > MAX_HEURISTIC_CANDIDATES {
            return Vec::new();
        }
        candidates
            .iter()
            .map(|&m_id| {
                (
                    self.interner.resolve(m_id).to_string(),
                    "CALLS_DYNAMIC",
                    ResolutionKind::AmbiguousHeuristic,
                )
            })
            .collect()
    }

    pub fn resolve(&self, file: &ParsedFile) -> (Vec<ResolvedEdge>, Vec<String>) {
        let (ids, unresolved) = self.resolve_ids(file);
        let edges = ids
            .into_iter()
            .map(|edge| ResolvedEdge {
                source_moniker: self.interner.resolve(edge.source_id).to_string(),
                target_moniker: self.interner.resolve(edge.target_id).to_string(),
                kind: edge.kind,
                resolution_kind: edge.resolution_kind,
                extractor: edge.extractor,
            })
            .collect();
        (edges, unresolved)
    }

    /// Resolve references while retaining interned IDs for memory-bounded ingestion.
    pub fn resolve_ids(&self, file: &ParsedFile) -> (Vec<ResolvedEdgeIds>, Vec<String>) {
        let mut edges = Vec::new();
        let mut unresolved = Vec::new();

        for call in &file.calls {
            if !call.is_member_call
                && self.is_blocked_external_import(
                    file,
                    file_of(&call.caller_moniker),
                    &call.callee_name,
                )
            {
                unresolved.push(call.callee_name.clone());
                continue;
            }
            let resolved =
                self.resolve_one(&call.caller_moniker, &call.callee_name, call.is_member_call);
            if resolved.is_empty() {
                unresolved.push(call.callee_name.clone());
            }
            let source_id = self.interner.get_id(&call.caller_moniker);
            let extractor = extractor_of(&call.caller_moniker);
            for (target, kind, resolution_kind) in resolved {
                let Some(source_id) = source_id else { continue };
                let Some(target_id) = self.interner.get_id(&target) else {
                    continue;
                };
                edges.push(ResolvedEdgeIds {
                    source_id,
                    target_id,
                    kind: kind.to_string(),
                    resolution_kind,
                    extractor: extractor.clone(),
                });
            }
        }

        for structural in &file.structural_edges {
            let candidates = self.candidates(&structural.target_name);
            if candidates.is_empty() {
                unresolved.push(structural.target_name.clone());
                continue;
            }
            if candidates.len() > MAX_HEURISTIC_CANDIDATES {
                unresolved.push(structural.target_name.clone());
                continue;
            }
            // Every one of several same-named candidates is an inherent
            // ambiguity (the reference alone can't disambiguate further),
            // same as `CALLS_DYNAMIC`'s own fan-out — never presented as
            // certain just because a structural edge kind sounds definite.
            let resolution_kind = if candidates.len() == 1 {
                ResolutionKind::UniqueGlobalExact
            } else {
                ResolutionKind::AmbiguousHeuristic
            };
            let extractor = extractor_of(&structural.source_moniker);
            for &candidate_id in candidates {
                let Some(source_id) = self.interner.get_id(&structural.source_moniker) else {
                    continue;
                };
                edges.push(ResolvedEdgeIds {
                    source_id,
                    target_id: candidate_id,
                    kind: structural.kind.as_str().to_string(),
                    resolution_kind,
                    extractor: extractor.clone(),
                });
            }
        }

        // Deduplicate unresolved references.
        unresolved.sort();
        unresolved.dedup();
        (edges, unresolved)
    }

    /// Only the references `self` alone can't resolve — retried against
    /// `fallback`'s index so the `federation` feature can match a
    /// reference in one repo to a symbol exported by a different,
    /// independently-indexed repo. Same by-short-name precision ceiling
    /// as `resolve`: a same-named-but-unrelated symbol can still match.
    pub fn resolve_cross_repo(
        &self,
        file: &ParsedFile,
        fallback: &ProjectIndex,
    ) -> Vec<ResolvedEdge> {
        let mut edges = Vec::new();

        for call in &file.calls {
            if !self.candidates(&call.callee_name).is_empty() {
                continue;
            }
            if !call.is_member_call
                && fallback.is_blocked_external_import(
                    file,
                    file_of(&call.caller_moniker),
                    &call.callee_name,
                )
            {
                continue;
            }
            let extractor = extractor_of(&call.caller_moniker);
            for (target, kind, _) in
                fallback.resolve_one(&call.caller_moniker, &call.callee_name, call.is_member_call)
            {
                edges.push(ResolvedEdge {
                    source_moniker: call.caller_moniker.clone(),
                    target_moniker: target,
                    kind: kind.to_string(),
                    // Cross-repo matching is by-short-name only across an
                    // independently-indexed project — even a single
                    // candidate carries more uncertainty than a same-repo
                    // unique match (this function's own doc comment: "a
                    // same-named-but-unrelated symbol can still match").
                    resolution_kind: ResolutionKind::AmbiguousHeuristic,
                    extractor: extractor.clone(),
                });
            }
        }

        for structural in &file.structural_edges {
            if !self.candidates(&structural.target_name).is_empty() {
                continue;
            }
            let extractor = extractor_of(&structural.source_moniker);
            for &candidate_id in fallback.candidates(&structural.target_name) {
                edges.push(ResolvedEdge {
                    source_moniker: structural.source_moniker.clone(),
                    target_moniker: fallback.interner.resolve(candidate_id).to_string(),
                    kind: structural.kind.as_str().to_string(),
                    resolution_kind: ResolutionKind::AmbiguousHeuristic,
                    extractor: extractor.clone(),
                });
            }
        }

        edges
    }

    fn is_blocked_external_import(
        &self,
        file: &ParsedFile,
        caller_file: &str,
        short_name: &str,
    ) -> bool {
        let Some(imp) = file
            .imported_symbols
            .iter()
            .find(|imp| imp.local_name == short_name)
        else {
            return false;
        };
        let candidates = self.candidates(short_name);
        if candidates
            .iter()
            .any(|&m_id| file_of(self.interner.resolve(m_id)) == caller_file)
        {
            return false;
        }
        if is_relative_module(&imp.module_path) {
            return false;
        }
        !candidates.iter().any(|&m_id| {
            let f = file_of(self.interner.resolve(m_id));
            file_matches_module(f, &imp.module_path) || crate_root_matches(f, &imp.module_path)
        })
    }
}

/// Does a Cargo-style crate directory in `file_path` (its component right
/// before `/src/`, hyphens read as underscores) equal `module_path`? A
/// Rust `use` records only its path's root segment (`use_root_segment`
/// in `extract/rust.rs`): for a sibling workspace crate that root is its
/// underscored crate name, e.g. `weave_graph_core`, never the file path
/// `crates/weave-graph-core/src/...` that `file_matches_module` compares
/// against — so a cross-crate import was always treated as external.
fn crate_root_matches(file_path: &str, module_path: &str) -> bool {
    let Some((before_src, _)) = file_path.rsplit_once("/src/") else {
        return false;
    };
    before_src
        .rsplit('/')
        .next()
        .is_some_and(|crate_dir| crate_dir.replace('-', "_") == module_path)
}

fn is_relative_module(module_path: &str) -> bool {
    module_path.starts_with('.')
        || module_path == "crate"
        || module_path.starts_with("crate::")
        || module_path == "self"
        || module_path.starts_with("self::")
        || module_path == "super"
        || module_path.starts_with("super::")
}

fn file_matches_module(file_path: &str, module_path: &str) -> bool {
    let normalized = module_path.replace("::", "/").replace('.', "/");
    let stem = file_path.rsplit_once('.').map_or(file_path, |(s, _)| s);
    stem == normalized
        || stem.ends_with(&format!("/{normalized}"))
        || stem.ends_with(&format!("/{normalized}/index"))
        || stem.ends_with(&format!("/{normalized}/mod"))
        || stem == format!("{normalized}/index")
        || stem == format!("{normalized}/mod")
}

#[cfg(test)]
mod tests;
