use std::error::Error;
use std::fmt::{Display, Formatter};
use std::time::{Duration, Instant};

use crate::engine::{DenseEngine, DenseEngineError, Engine, SparseEngine};
use crate::hashlife::{HashlifeEngine, HashlifeError};
use crate::model::BoundingBox;
use crate::report::{EngineReport, MemoryUsage};
use crate::workloads::Workload;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EngineKind {
    Dense,
    Sparse,
    Hashlife,
}

impl EngineKind {
    pub const fn all() -> [Self; 3] {
        [Self::Dense, Self::Sparse, Self::Hashlife]
    }

    pub fn parse(value: &str) -> Option<Self> {
        match value {
            "dense" => Some(Self::Dense),
            "sparse" => Some(Self::Sparse),
            "hashlife" => Some(Self::Hashlife),
            _ => None,
        }
    }

    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Dense => "dense",
            Self::Sparse => "sparse",
            Self::Hashlife => "hashlife",
        }
    }
}

#[derive(Debug)]
pub enum BenchmarkError {
    Dense(DenseEngineError),
    Hashlife(HashlifeError),
    InvalidConfiguration(String),
    InconsistentSamples {
        workload: String,
        engine: EngineKind,
    },
}

impl Display for BenchmarkError {
    fn fmt(&self, f: &mut Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Dense(error) => Display::fmt(error, f),
            Self::Hashlife(error) => Display::fmt(error, f),
            Self::InvalidConfiguration(message) => f.write_str(message),
            Self::InconsistentSamples { workload, engine } => write!(
                f,
                "benchmark samples produced inconsistent results for {workload} on {}",
                engine.as_str()
            ),
        }
    }
}

impl Error for BenchmarkError {
    fn source(&self) -> Option<&(dyn Error + 'static)> {
        match self {
            Self::Dense(error) => Some(error),
            Self::Hashlife(error) => Some(error),
            Self::InvalidConfiguration(_) | Self::InconsistentSamples { .. } => None,
        }
    }
}

impl From<DenseEngineError> for BenchmarkError {
    fn from(error: DenseEngineError) -> Self {
        Self::Dense(error)
    }
}

impl From<HashlifeError> for BenchmarkError {
    fn from(error: HashlifeError) -> Self {
        Self::Hashlife(error)
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BenchmarkResult {
    engine: EngineKind,
    workload_name: String,
    generations: u64,
    population: usize,
    bounding_box: Option<BoundingBox>,
    elapsed: Duration,
    memory: MemoryUsage,
    metrics: Vec<(String, String)>,
}

impl BenchmarkResult {
    pub fn from_engine_report(
        engine: EngineKind,
        workload_name: impl Into<String>,
        elapsed: Duration,
        report: &EngineReport,
    ) -> Self {
        Self {
            engine,
            workload_name: workload_name.into(),
            generations: report.generation(),
            population: report.population(),
            bounding_box: report.bounding_box(),
            elapsed,
            memory: report.memory(),
            metrics: report.metrics().to_vec(),
        }
    }

    pub fn engine(&self) -> EngineKind {
        self.engine
    }

    pub fn workload_name(&self) -> &str {
        &self.workload_name
    }

    pub fn generations(&self) -> u64 {
        self.generations
    }

    pub fn population(&self) -> usize {
        self.population
    }

    pub fn bounding_box(&self) -> Option<BoundingBox> {
        self.bounding_box
    }

    pub fn elapsed(&self) -> Duration {
        self.elapsed
    }

    pub fn memory(&self) -> MemoryUsage {
        self.memory
    }

    pub fn metrics(&self) -> &[(String, String)] {
        &self.metrics
    }

    pub fn elapsed_millis(&self) -> f64 {
        self.elapsed.as_secs_f64() * 1000.0
    }

    pub fn csv_header() -> &'static str {
        "engine,workload,generations,population,elapsed_ms,current_heap_bytes,peak_heap_bytes,memory_method,bbox_min_x,bbox_max_x,bbox_min_y,bbox_max_y,metrics"
    }

    pub fn to_csv_row(&self) -> String {
        let metrics = self.metrics_string();
        match self.bounding_box {
            Some(bounds) => format!(
                "{},{},{},{},{:.3},{},{},{},{},{},{},{},{}",
                self.engine.as_str(),
                self.workload_name,
                self.generations,
                self.population,
                self.elapsed_millis(),
                self.memory.current_heap_bytes(),
                self.memory.peak_heap_bytes(),
                self.memory.method(),
                bounds.min_x,
                bounds.max_x,
                bounds.min_y,
                bounds.max_y,
                metrics,
            ),
            None => format!(
                "{},{},{},{},{:.3},{},{},{},,,,,{}",
                self.engine.as_str(),
                self.workload_name,
                self.generations,
                self.population,
                self.elapsed_millis(),
                self.memory.current_heap_bytes(),
                self.memory.peak_heap_bytes(),
                self.memory.method(),
                metrics,
            ),
        }
    }

    pub fn to_json_object(&self) -> String {
        let bbox = match self.bounding_box {
            Some(bounds) => format!(
                "{{\"min_x\":{},\"max_x\":{},\"min_y\":{},\"max_y\":{}}}",
                bounds.min_x, bounds.max_x, bounds.min_y, bounds.max_y
            ),
            None => "null".to_string(),
        };
        let metrics = self
            .metrics
            .iter()
            .map(|(key, value)| format!("\"{}\":\"{}\"", escape_json(key), escape_json(value)))
            .collect::<Vec<_>>()
            .join(",");

        format!(
            "{{\"engine\":\"{}\",\"workload\":\"{}\",\"generations\":{},\"population\":{},\"elapsed_ms\":{:.3},\"memory\":{{\"current_heap_bytes\":{},\"peak_heap_bytes\":{},\"method\":\"{}\"}},\"bounding_box\":{},\"metrics\":{{{}}}}}",
            self.engine.as_str(),
            escape_json(&self.workload_name),
            self.generations,
            self.population,
            self.elapsed_millis(),
            self.memory.current_heap_bytes(),
            self.memory.peak_heap_bytes(),
            self.memory.method(),
            bbox,
            metrics,
        )
    }

    fn metrics_string(&self) -> String {
        self.metrics
            .iter()
            .map(|(key, value)| format!("{key}={value}"))
            .collect::<Vec<_>>()
            .join(";")
    }
}

pub fn run_workload_benchmark(
    workload: &Workload,
    engine_kind: EngineKind,
) -> Result<BenchmarkResult, BenchmarkError> {
    match engine_kind {
        EngineKind::Dense => {
            let mut engine =
                DenseEngine::from_pattern(workload.pattern(), workload.dense_padding())?;
            Ok(time_engine(engine_kind, workload, &mut engine))
        }
        EngineKind::Sparse => {
            let mut engine = SparseEngine::from_pattern(workload.pattern());
            Ok(time_engine(engine_kind, workload, &mut engine))
        }
        EngineKind::Hashlife => {
            let mut engine = HashlifeEngine::from_pattern(workload.pattern())?;
            Ok(time_engine(engine_kind, workload, &mut engine))
        }
    }
}

pub fn run_all_workload_benchmarks(
    workload: &Workload,
) -> Result<Vec<BenchmarkResult>, BenchmarkError> {
    EngineKind::all()
        .into_iter()
        .map(|engine_kind| run_workload_benchmark(workload, engine_kind))
        .collect()
}

fn time_engine<E>(engine_kind: EngineKind, workload: &Workload, engine: &mut E) -> BenchmarkResult
where
    E: Engine,
{
    let start = Instant::now();
    engine.advance(workload.generations());
    let elapsed = start.elapsed();
    let report = engine.report();

    BenchmarkResult::from_engine_report(engine_kind, workload.name(), elapsed, &report)
}

pub fn benchmark_results_to_csv(results: &[BenchmarkResult]) -> String {
    let mut output = String::from(BenchmarkResult::csv_header());
    for result in results {
        output.push('\n');
        output.push_str(&result.to_csv_row());
    }
    output
}

pub fn benchmark_results_to_json(results: &[BenchmarkResult]) -> String {
    let body = results
        .iter()
        .map(BenchmarkResult::to_json_object)
        .collect::<Vec<_>>()
        .join(",\n");
    format!("[\n{}\n]", body)
}

fn escape_json(value: &str) -> String {
    value.replace('\\', "\\\\").replace('"', "\\\"")
}

#[cfg(test)]
mod tests {
    use crate::workloads::builtin_workload;

    use super::{
        EngineKind, benchmark_results_to_csv, benchmark_results_to_json,
        run_all_workload_benchmarks, run_workload_benchmark,
    };

    #[test]
    fn single_workload_benchmark_runs_for_sparse() {
        let workload = builtin_workload("glider-short").expect("workload should exist");
        let result =
            run_workload_benchmark(&workload, EngineKind::Sparse).expect("benchmark should run");

        assert_eq!(result.engine(), EngineKind::Sparse);
        assert_eq!(result.generations(), workload.generations());
        assert!(result.population() > 0);
    }

    #[test]
    fn all_benchmarks_return_one_result_per_engine() {
        let workload = builtin_workload("tiled-blinkers-small").expect("workload should exist");
        let results = run_all_workload_benchmarks(&workload).expect("benchmarks should run");

        assert_eq!(results.len(), 3);
    }

    #[test]
    fn csv_row_contains_workload_name() {
        let workload = builtin_workload("glider-short").expect("workload should exist");
        let result =
            run_workload_benchmark(&workload, EngineKind::Dense).expect("benchmark should run");

        assert!(result.to_csv_row().contains("glider-short"));
    }

    #[test]
    fn sparse_benchmark_exposes_metrics() {
        let workload = builtin_workload("glider-short").expect("workload should exist");
        let result =
            run_workload_benchmark(&workload, EngineKind::Sparse).expect("benchmark should run");

        assert!(!result.metrics().is_empty());
        assert!(
            result
                .metrics()
                .iter()
                .any(|(key, _)| key == "last_candidate_cells")
        );
    }

    #[test]
    fn benchmark_results_to_json_mentions_engine_and_workload() {
        let workload = builtin_workload("glider-short").expect("workload should exist");
        let result =
            run_workload_benchmark(&workload, EngineKind::Sparse).expect("benchmark should run");
        let json = benchmark_results_to_json(&[result]);

        assert!(json.contains("\"engine\":\"sparse\""));
        assert!(json.contains("\"workload\":\"glider-short\""));
    }

    #[test]
    fn benchmark_result_respects_workload_generation_overrides() {
        let workload = builtin_workload("glider-short")
            .expect("workload should exist")
            .with_overrides(Some(12), Some(18));
        let result =
            run_workload_benchmark(&workload, EngineKind::Sparse).expect("benchmark should run");

        assert_eq!(result.generations(), 12);
        assert_eq!(result.workload_name(), "glider-short");
    }

    #[test]
    fn benchmark_serializers_include_overridden_generation_values() {
        let workload = builtin_workload("glider-short")
            .expect("workload should exist")
            .with_overrides(Some(12), Some(18));
        let result =
            run_workload_benchmark(&workload, EngineKind::Sparse).expect("benchmark should run");

        let csv = benchmark_results_to_csv(std::slice::from_ref(&result));
        let json = benchmark_results_to_json(&[result]);

        assert!(csv.contains(",glider-short,12,"));
        assert!(json.contains("\"workload\":\"glider-short\""));
        assert!(json.contains("\"generations\":12"));
    }

    #[test]
    fn benchmark_serializers_expose_structured_memory_measurements() {
        let workload = builtin_workload("glider-short").expect("workload should exist");
        let result =
            run_workload_benchmark(&workload, EngineKind::Sparse).expect("benchmark should run");

        let csv = benchmark_results_to_csv(std::slice::from_ref(&result));
        let json = benchmark_results_to_json(&[result]);

        assert!(csv.starts_with(
            "engine,workload,generations,population,elapsed_ms,current_heap_bytes,peak_heap_bytes,memory_method"
        ));
        assert!(json.contains("\"memory\":{\"current_heap_bytes\":"));
        assert!(json.contains("\"peak_heap_bytes\":"));
        assert!(json.contains("\"method\":\"hash-table-capacity-estimate\""));
    }

    #[test]
    fn hashlife_benchmark_exposes_jump_and_cache_metrics() {
        let workload = builtin_workload("glider-short").expect("workload should exist");
        let result = run_workload_benchmark(&workload, EngineKind::Hashlife)
            .expect("Hashlife benchmark should run");

        assert_eq!(result.engine(), EngineKind::Hashlife);
        assert!(
            result
                .metrics()
                .iter()
                .any(|(key, value)| key == "hashlife_jumps" && value != "0")
        );
        assert_eq!(
            result.memory().method(),
            "arena-and-cache-capacity-estimate"
        );
    }
}
