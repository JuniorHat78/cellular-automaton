pub mod adaptive;
pub mod bench;
pub mod benchmark_input;
pub mod benchmark_session;
pub mod corpus;
pub mod engine;
pub mod generators;
pub mod hashlife;
pub mod model;
pub mod patterns;
pub mod process_memory;
pub mod report;
pub mod rle;
pub mod verify;
pub mod workloads;

pub use adaptive::{
    AdaptiveEngine, AdaptiveError, AdvanceOutcome, CellEdit, DEFAULT_HASHLIFE_JUMP_THRESHOLD,
    EditBatch, GenerationDelta,
};
pub use bench::{
    BenchmarkError, BenchmarkResult, EngineKind, benchmark_results_to_csv,
    benchmark_results_to_json, run_all_workload_benchmarks, run_workload_benchmark,
};
pub use benchmark_input::{BenchmarkInputError, resolve_pattern_source, resolve_workload_source};
pub use benchmark_session::{
    BenchmarkMetadata, BenchmarkReport, BenchmarkRunConfig, BenchmarkStatistics, BenchmarkSummary,
    CacheMode, ProcessMemorySummary, benchmark_report_to_csv, benchmark_report_to_json,
    run_benchmark_series,
};
pub use corpus::{CorpusEntry, corpus_entries, corpus_workload, corpus_workloads};
pub use engine::{DenseEngine, DenseEngineError, Engine, SparseEngine, SparseEngineStats};
pub use generators::{
    GeneratorError, clustered_random, random_dense, random_sparse, scatter, tile,
};
pub use hashlife::{
    HashlifeEngine, HashlifeError, HashlifeInterner, HashlifeNodeId, HashlifeStats,
};
pub use model::{BoundingBox, Cell, Pattern, Universe};
pub use process_memory::{ProcessMemoryUsage, current_process_memory};
pub use report::{EngineReport, MemoryUsage};
pub use rle::{RleError, parse_rle, serialize_rle};
pub use verify::{
    AllEngineComparisonResult, ComparisonResult, VerificationError, compare_all_engines,
    compare_dense_and_sparse,
};
pub use workloads::{
    Workload, WorkloadCategory, all_workloads, builtin_workload, builtin_workloads,
    huge_jump_workloads, named_workloads, workload,
};
