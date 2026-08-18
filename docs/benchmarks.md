# Benchmark methodology

## Timing boundary

Both benchmark paths construct the selected engine before starting the timer.
The timed region is only `Engine::advance`. Engine setup, warm-cache reset,
snapshot extraction, terminal rendering, serialization, and file writes are
excluded.

Use a release build for performance work. The legacy path, selected when no
session option is present, emits one sanity sample in the original row schema.
Supplying `--repeat`, `--warmup`, `--cache`, or `--process-memory` selects the
schema-v2 session path.

## Repeated sessions

A session records every advancement time in execution order and calculates:

- minimum, median, arithmetic mean, nearest-rank 95th percentile, and maximum;
- timing standard deviation using the population formula;
- the maximum engine-owned peak estimate observed across samples.

`--repeat N` controls timed samples. `--warmup N` runs untimed samples first.
The repeat count must be at least one. Every sample must produce the same final
generation, population, and bounding box; a mismatch fails the series instead
of silently summarizing nondeterministic results.

Cache modes have precise meanings:

- `--cache cold` constructs a fresh engine for every timed sample. Optional
  warmups prepare the process and allocator, but their engine state is discarded.
- `--cache warm` retains one Hashlife interner and future cache. The seed is
  restored outside the timer before each sample. If no explicit warmup count is
  supplied, one warmup is used.
- Dense and sparse engines have no reusable future cache. In warm mode they still
  receive untimed warmups, then use a fresh engine for every timed sample.

Raw values are stored as `timing_ms.values` in JSON and
`sample_values_ms` in CSV. These make outlier and rounding checks possible.

## Metadata and schema

Schema-v2 reports include:

- Unix timestamp, package version, Rust compiler, release/debug profile, target,
  operating system, architecture, logical CPU count, and machine name;
- Git revision when the workspace is a Git checkout, otherwise `unavailable`;
- session configuration, raw timing samples, summary statistics, result state,
  memory measurements, and engine-specific metrics.

JSON keeps metadata and measurements structured. CSV stores raw timing samples
and engine metrics as semicolon-separated fields. The CLI tests both serializers,
and generated reports are parsed again after writing.

## Memory semantics

Engine memory and process memory are intentionally separate:

- Dense (`vec-bool-capacity`) counts both bit-packed board capacities.
- Sparse (`hash-table-capacity-estimate`) models live-set and temporary neighbor
  table capacities, including an estimated control byte per slot.
- Hashlife (`arena-and-cache-capacity-estimate`) models the node arena, interning
  map, empty-node table, and exponent-aware future cache.

These engine-owned values are structural estimates. They exclude stack space,
allocator metadata, unrelated runtime allocations, and executable pages.

`--process-memory` adds a platform sample after each timed run:

- Windows uses `GetProcessMemoryInfo`. Resident memory is the working set, peak
  resident memory is the process-lifetime peak working set, and private bytes
  are reported separately.
- Linux reads `VmRSS`, `VmHWM`, and `RssAnon` from `/proc/self/status`.
- Other platforms report process memory as unavailable without failing the run.

The process high-water mark can predate the individual benchmark series and is
not an allocation trace. Compare it only with that limitation in mind.

## Workload groups

`bench all` runs the 12 routine generated/corpus workloads across the selected
engine or, by default, all three engines. It intentionally excludes huge jumps
so an ordinary command cannot start an impractical dense or sparse run.

`bench huge` runs seven protected Hashlife-only cases:

- gliders at `2^10`, `2^20`, `2^32`, and `2^40` generations;
- a stable block at `2^50`;
- a pulsar after `3 * 2^18` generations;
- a Gosper glider gun at `2^16`.

Named huge workloads also resolve individually. They default to Hashlife and
reject explicit dense/sparse selection.

## Reproducing reports remotely

```powershell
gh workflow run benchmarks.yml -f routine_repeats=15 -f huge_repeats=31 -f warmups=5
gh run list --workflow benchmarks.yml --limit 1
```

The manually triggered workflow performs a release test/build before timing,
records the runner image, CPU model, compiler, commit, and run identifiers,
validates the report schema and exact huge-jump invariants, then uploads the JSON
reports and metadata as one artifact. The checked-in reports are downloaded from
that artifact; laptop-generated JSON is ignored by default.

GitHub-hosted runners also have scheduling and virtualization noise. Repetitions,
raw samples, and medians reduce the effect but do not turn a shared runner into a
dedicated benchmark machine. See [results/milestone-6.md](results/milestone-6.md)
for the recorded environment and findings.
