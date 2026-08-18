# cellular-automaton

Rust workspace for Conway's Game of Life with three differentially verified engines (dense oracle, sparse stepper, and canonical-quadtree Hashlife up to generation $2^{50}$), a CLI benchmark suite, and a local WASM/WebGPU browser studio.

## Workspace

- `crates/life-core` — shared 64-bit coordinate universe, dense/sparse/Hashlife engines, RLE parser/serializer, three-engine differential verifier, and benchmark/memory harness
- `crates/life-cli` — CLI for simulation, cross-engine verification, RLE export, and repeated JSON/CSV benchmarking
- `crates/life-wasm` — WASM bindings for the worker-owned engine
- `crates/life-studio-host` — loopback server for the offline browser studio (`apps/studio`, WebGPU with Canvas 2D fallback)
- `benchmarks/corpus` — embedded RLE benchmark corpus
- `xtask` — workspace build/automation tasks

## Quickstart

```bash
# Run test suite (including three-engine differential verification)
cargo test --workspace

# Run CLI help / benchmarks
cargo run --release -p life-cli -- --help
```

Additional technical notes live in `docs/` (`architecture.md`, `hashlife.md`, `benchmarks.md`, `studio.md`).
