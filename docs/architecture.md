# Architecture

## Boundaries and data flow

`life-core` owns state, algorithms, source resolution, verification,
measurements, and report schemas. `life-cli` owns the terminal frontend.
`life-wasm` is a narrow browser ABI, `life-studio-host` is the loopback/portable
delivery host, and `xtask` owns reproducible build orchestration.

```text
name / built-in pattern / RLE path
                |
                v
      benchmark_input.rs
                |
                v
            Workload
     (pattern, generations, padding,
        standard-or-huge category)
                |
        +-------+--------+
        |       |        |
      dense   sparse   Hashlife
        |       |        |
        +-------+--------+
                |
          EngineReport
                |
       BenchmarkResult samples
                |
       benchmark_session.rs
   (statistics + metadata + memory)
                |
          plain / CSV / JSON
```

The browser path is independent of the benchmark path:

```text
native TypeScript UI + camera
          | commands / transferable BigInt64Array buffers
          v
 dedicated simulation worker ------> disposable Hashlife jump worker
          |
          v
  life-wasm -> AdaptiveEngine -> sparse stepping / Hashlife jump
          |
          +---- exact delta timeline (worker memory only)
          |
          +---- frame snapshots -> WebGPU / Canvas 2D

IndexedDB <---- versioned document snapshots ---- main thread
```

## Shared model

`Cell` uses signed 64-bit coordinates. Neighbor enumeration omits positions
outside that public domain instead of wrapping. `Pattern` is named
generation-zero input. `Universe` is a canonical, ordered snapshot at a specific
generation. `BoundingBox` uses overflow-safe `u128` span calculations and
saturating convenience dimensions.

`Engine` defines generation, population, bounds, live-cell extraction, stepping,
advancement, metrics, memory reporting, and snapshots. Optimized engines remain
convertible to ordinary cells for exact differential tests.

## Engines

The dense engine owns two bit-packed, fixed-size boards. Its checked construction
converts 64-bit world coordinates into bounded board indices and reports layout
or allocation errors.

The sparse engine owns a hash set of live cells. Each step counts neighbors in a
temporary hash map and constructs a new set. It is the unbounded, step-by-step
oracle for Hashlife.

The adaptive engine keeps sparse state as its editable canonical representation.
Ordinary advancement reports exact per-generation birth/death deltas. Explicit
forward advances of 64 generations or more construct a Hashlife engine, perform
the jump, and normalize the result back into sparse state at the absolute
generation.

The Hashlife engine stores canonical square regions in an arena. Identical leaf
and branch keys share a node ID. Its future cache maps `(node ID, jump exponent)`
to a centered half-size result. Full and generalized partial recurrences handle
power-of-two jumps, and arbitrary requests are composed from those jumps. See
[hashlife.md](hashlife.md).

## Workloads and inputs

`workloads.rs` defines deterministic generated cases, the routine aggregate, and
a separate protected huge-jump suite. `corpus.rs` embeds RLE files at compile time
and attaches benchmark policy. `benchmark_input.rs` resolves generated names,
corpus names, built-in patterns, and arbitrary files behind typed errors; no
filesystem resolution logic lives in the CLI.

`bench all` excludes huge workloads. `bench huge` and individual huge names
route to Hashlife unless the caller explicitly requests Hashlife; dense/sparse
selection is rejected before execution.

## Measurement layers

`bench.rs` owns one benchmark execution and the legacy row schema.
`benchmark_session.rs` composes repetitions, warmups, cache policy, deterministic
sample checks, raw timings, summary statistics, and environment metadata into
schema-v2 reports.

Engine reports carry portable capacity estimates. `process_memory.rs` optionally
adds a distinct Windows or Linux process measurement. Keeping these surfaces
separate prevents a structural engine estimate from being mislabeled as RSS.

## Verification and errors

`compare_dense_and_sparse` remains a compatibility API. `compare_all_engines` is
the primary routine correctness gate and requires exact `Universe` equality.
Huge tests add mathematical or periodic oracles where stepwise comparison is
intentionally infeasible.

Malformed RLE and unknown inputs return `BenchmarkInputError`. Dense layout and
allocation failures, Hashlife level/jump failures, invalid benchmark
configuration, and inconsistent repeated samples stay typed through the core
API. Embedded corpus parse failures panic because those assets are build-time
project invariants covered by tests.
