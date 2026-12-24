//! TTFT and routing latency benchmarks.
//! Deterministic fallback router serves as graceful-degradation floor;
//! `llama-cli` path is benched only if `WEAVE_SLM_BENCH_MODEL` is set,
//! preserving zero-network offline execution invariants.
//!
//! `weave-graph-cli` is a bin-only package, so the module is included
//! by path. `required-features = ["slm"]` in Cargo.toml skips building
//! this target entirely without the feature — an empty `#![cfg(...)]`
//! file has no `main`, which criterion's macro can't produce from nothing.
#![cfg(feature = "slm")]

#[path = "../src/fs_safety.rs"]
// Standalone bench compilation sees only a slice of the module's
// internal API — dead-code analysis is meaningless in this context.
// Cargo also builds bench targets with `cfg(test)` active, pulling in
// its own test submodule, whose `use super::*` the bench body never
// otherwise touches.
#[expect(dead_code)]
#[expect(unused_imports)]
mod fs_safety;
#[path = "../src/slm.rs"]
#[expect(dead_code)]
mod slm;

use criterion::{Criterion, criterion_group, criterion_main};
use std::hint::black_box;

use slm::{FuzzyRouter, HELD_OUT, HeldOutPrompt, IntentRouter, LlamaCliRouter};

fn route_all(router: &dyn IntentRouter) {
    for prompt in HELD_OUT.iter() {
        let table = symbol_table(prompt);
        black_box(router.route(prompt.question, &table).ok());
    }
}

fn symbol_table(prompt: &HeldOutPrompt) -> Vec<String> {
    prompt
        .symbol_table
        .iter()
        .map(|s| (*s).to_string())
        .collect()
}

fn bench_deterministic(c: &mut Criterion) {
    let mut group = c.benchmark_group("slm_routing");
    group.throughput(criterion::Throughput::Elements(HELD_OUT.len() as u64));
    group.bench_function("deterministic_held_out_set", |b| {
        b.iter(|| route_all(black_box(&FuzzyRouter)))
    });
    group.finish();
}

fn bench_model_router_when_available(c: &mut Criterion) {
    let mut group = c.benchmark_group("slm_routing");
    match std::env::var("WEAVE_SLM_BENCH_MODEL") {
        Ok(model) if slm::model_available(&model) => {
            let router = LlamaCliRouter::new(&model);
            group.bench_function("model_router_held_out_set", |b| {
                b.iter(|| route_all(black_box(&router)))
            });
        }
        Ok(model) => {
            eprintln!("skipping model bench: {model} not downloaded (weave slm pull first)")
        }
        Err(_) => eprintln!(
            "skipping model bench: WEAVE_SLM_BENCH_MODEL unset (weights are never fetched by a bench)"
        ),
    }
    group.finish();
}

criterion_group!(
    benches,
    bench_deterministic,
    bench_model_router_when_available
);
criterion_main!(benches);
