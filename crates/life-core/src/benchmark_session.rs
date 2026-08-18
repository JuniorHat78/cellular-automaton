use std::time::{Instant, SystemTime, UNIX_EPOCH};

use crate::bench::{BenchmarkError, BenchmarkResult, EngineKind, run_workload_benchmark};
use crate::engine::Engine;
use crate::hashlife::HashlifeEngine;
use crate::model::BoundingBox;
use crate::process_memory::{ProcessMemoryUsage, current_process_memory};
use crate::workloads::Workload;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CacheMode {
    Cold,
    Warm,
}

impl CacheMode {
    pub fn parse(value: &str) -> Option<Self> {
        match value {
            "cold" => Some(Self::Cold),
            "warm" => Some(Self::Warm),
            _ => None,
        }
    }

    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Cold => "cold",
            Self::Warm => "warm",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct BenchmarkRunConfig {
    repeats: usize,
    warmup_runs: usize,
    cache_mode: CacheMode,
    sample_process_memory: bool,
}

impl BenchmarkRunConfig {
    pub fn new(
        repeats: usize,
        warmup_runs: usize,
        cache_mode: CacheMode,
        sample_process_memory: bool,
    ) -> Result<Self, BenchmarkError> {
        if repeats == 0 {
            return Err(BenchmarkError::InvalidConfiguration(
                "benchmark repeat count must be at least 1".to_string(),
            ));
        }
        Ok(Self {
            repeats,
            warmup_runs,
            cache_mode,
            sample_process_memory,
        })
    }

    pub const fn repeats(self) -> usize {
        self.repeats
    }

    pub const fn warmup_runs(self) -> usize {
        self.warmup_runs
    }

    pub const fn cache_mode(self) -> CacheMode {
        self.cache_mode
    }

    pub const fn sample_process_memory(self) -> bool {
        self.sample_process_memory
    }
}

impl Default for BenchmarkRunConfig {
    fn default() -> Self {
        Self {
            repeats: 1,
            warmup_runs: 0,
            cache_mode: CacheMode::Cold,
            sample_process_memory: false,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BenchmarkMetadata {
    timestamp_unix_ms: u128,
    package_version: &'static str,
    rustc_version: &'static str,
    build_profile: &'static str,
    build_target: &'static str,
    operating_system: &'static str,
    architecture: &'static str,
    logical_cpus: usize,
    machine_name: Option<String>,
    git_revision: &'static str,
}

impl BenchmarkMetadata {
    pub fn capture() -> Self {
        let timestamp_unix_ms = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap_or_default()
            .as_millis();
        let machine_name = std::env::var("COMPUTERNAME")
            .or_else(|_| std::env::var("HOSTNAME"))
            .ok()
            .filter(|value| !value.trim().is_empty());
        Self {
            timestamp_unix_ms,
            package_version: env!("CARGO_PKG_VERSION"),
            rustc_version: env!("LIFE_RUSTC_VERSION"),
            build_profile: env!("LIFE_BUILD_PROFILE"),
            build_target: env!("LIFE_BUILD_TARGET"),
            operating_system: std::env::consts::OS,
            architecture: std::env::consts::ARCH,
            logical_cpus: std::thread::available_parallelism().map_or(1, usize::from),
            machine_name,
            git_revision: env!("LIFE_GIT_REVISION"),
        }
    }

    pub const fn timestamp_unix_ms(&self) -> u128 {
        self.timestamp_unix_ms
    }

    pub const fn package_version(&self) -> &'static str {
        self.package_version
    }

    pub const fn rustc_version(&self) -> &'static str {
        self.rustc_version
    }

    pub const fn build_profile(&self) -> &'static str {
        self.build_profile
    }

    pub const fn build_target(&self) -> &'static str {
        self.build_target
    }

    pub const fn operating_system(&self) -> &'static str {
        self.operating_system
    }

    pub const fn architecture(&self) -> &'static str {
        self.architecture
    }

    pub const fn logical_cpus(&self) -> usize {
        self.logical_cpus
    }

    pub fn machine_name(&self) -> Option<&str> {
        self.machine_name.as_deref()
    }

    pub const fn git_revision(&self) -> &'static str {
        self.git_revision
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct BenchmarkStatistics {
    samples: usize,
    minimum_ms: f64,
    median_ms: f64,
    mean_ms: f64,
    percentile_95_ms: f64,
    maximum_ms: f64,
    standard_deviation_ms: f64,
}

impl BenchmarkStatistics {
    fn from_results(results: &[BenchmarkResult]) -> Self {
        let mut values = results
            .iter()
            .map(BenchmarkResult::elapsed_millis)
            .collect::<Vec<_>>();
        values.sort_by(f64::total_cmp);
        let samples = values.len();
        let mean_ms = values.iter().sum::<f64>() / samples as f64;
        let median_ms = if samples % 2 == 0 {
            (values[samples / 2 - 1] + values[samples / 2]) / 2.0
        } else {
            values[samples / 2]
        };
        let percentile_index = ((samples as f64 * 0.95).ceil() as usize)
            .saturating_sub(1)
            .min(samples - 1);
        let variance = values
            .iter()
            .map(|value| {
                let difference = value - mean_ms;
                difference * difference
            })
            .sum::<f64>()
            / samples as f64;
        Self {
            samples,
            minimum_ms: values[0],
            median_ms,
            mean_ms,
            percentile_95_ms: values[percentile_index],
            maximum_ms: values[samples - 1],
            standard_deviation_ms: variance.sqrt(),
        }
    }

    pub const fn samples(self) -> usize {
        self.samples
    }

    pub const fn minimum_ms(self) -> f64 {
        self.minimum_ms
    }

    pub const fn median_ms(self) -> f64 {
        self.median_ms
    }

    pub const fn mean_ms(self) -> f64 {
        self.mean_ms
    }

    pub const fn percentile_95_ms(self) -> f64 {
        self.percentile_95_ms
    }

    pub const fn maximum_ms(self) -> f64 {
        self.maximum_ms
    }

    pub const fn standard_deviation_ms(self) -> f64 {
        self.standard_deviation_ms
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ProcessMemorySummary {
    baseline_resident_bytes: usize,
    final_resident_bytes: usize,
    peak_resident_bytes: usize,
    maximum_private_bytes: Option<usize>,
    method: &'static str,
}

impl ProcessMemorySummary {
    fn from_measurements(
        baseline: Option<ProcessMemoryUsage>,
        measurements: &[ProcessMemoryUsage],
    ) -> Option<Self> {
        let baseline = baseline?;
        let final_measurement = measurements.last().copied().unwrap_or(baseline);
        Some(Self {
            baseline_resident_bytes: baseline.resident_bytes(),
            final_resident_bytes: final_measurement.resident_bytes(),
            peak_resident_bytes: measurements
                .iter()
                .map(|memory| memory.peak_resident_bytes())
                .max()
                .unwrap_or_else(|| baseline.peak_resident_bytes()),
            maximum_private_bytes: measurements
                .iter()
                .filter_map(|memory| memory.private_bytes())
                .max()
                .or_else(|| baseline.private_bytes()),
            method: final_measurement.method(),
        })
    }

    pub const fn baseline_resident_bytes(self) -> usize {
        self.baseline_resident_bytes
    }

    pub const fn final_resident_bytes(self) -> usize {
        self.final_resident_bytes
    }

    pub const fn peak_resident_bytes(self) -> usize {
        self.peak_resident_bytes
    }

    pub const fn maximum_private_bytes(self) -> Option<usize> {
        self.maximum_private_bytes
    }

    pub const fn method(self) -> &'static str {
        self.method
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct BenchmarkSummary {
    representative: BenchmarkResult,
    cache_mode: CacheMode,
    warmup_runs: usize,
    sample_milliseconds: Vec<f64>,
    statistics: BenchmarkStatistics,
    maximum_engine_peak_heap_bytes: usize,
    process_memory: Option<ProcessMemorySummary>,
}

impl BenchmarkSummary {
    pub fn representative(&self) -> &BenchmarkResult {
        &self.representative
    }

    pub const fn cache_mode(&self) -> CacheMode {
        self.cache_mode
    }

    pub const fn warmup_runs(&self) -> usize {
        self.warmup_runs
    }

    /// Advancement-only wall-clock samples in execution order.
    pub fn sample_milliseconds(&self) -> &[f64] {
        &self.sample_milliseconds
    }

    pub const fn statistics(&self) -> BenchmarkStatistics {
        self.statistics
    }

    pub const fn maximum_engine_peak_heap_bytes(&self) -> usize {
        self.maximum_engine_peak_heap_bytes
    }

    pub const fn process_memory(&self) -> Option<ProcessMemorySummary> {
        self.process_memory
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct BenchmarkReport {
    metadata: BenchmarkMetadata,
    config: BenchmarkRunConfig,
    results: Vec<BenchmarkSummary>,
}

impl BenchmarkReport {
    pub fn new(config: BenchmarkRunConfig, results: Vec<BenchmarkSummary>) -> Self {
        Self {
            metadata: BenchmarkMetadata::capture(),
            config,
            results,
        }
    }

    pub fn metadata(&self) -> &BenchmarkMetadata {
        &self.metadata
    }

    pub const fn config(&self) -> BenchmarkRunConfig {
        self.config
    }

    pub fn results(&self) -> &[BenchmarkSummary] {
        &self.results
    }
}

pub fn run_benchmark_series(
    workload: &Workload,
    engine_kind: EngineKind,
    config: BenchmarkRunConfig,
) -> Result<BenchmarkSummary, BenchmarkError> {
    let baseline = config
        .sample_process_memory()
        .then(current_process_memory)
        .flatten();
    let mut process_measurements = Vec::with_capacity(config.repeats());
    let results = if config.cache_mode() == CacheMode::Warm && engine_kind == EngineKind::Hashlife {
        run_warm_hashlife_series(workload, config, &mut process_measurements)?
    } else {
        for _ in 0..config.warmup_runs() {
            let _ = run_workload_benchmark(workload, engine_kind)?;
        }
        let mut results = Vec::with_capacity(config.repeats());
        for _ in 0..config.repeats() {
            results.push(run_workload_benchmark(workload, engine_kind)?);
            record_process_memory(config, &mut process_measurements);
        }
        results
    };

    ensure_consistent_samples(&results)?;
    let sample_milliseconds = results
        .iter()
        .map(BenchmarkResult::elapsed_millis)
        .collect();
    let statistics = BenchmarkStatistics::from_results(&results);
    let maximum_engine_peak_heap_bytes = results
        .iter()
        .map(|result| result.memory().peak_heap_bytes())
        .max()
        .unwrap_or(0);
    let representative = results
        .last()
        .expect("validated repeat count guarantees a sample")
        .clone();
    Ok(BenchmarkSummary {
        representative,
        cache_mode: config.cache_mode(),
        warmup_runs: config.warmup_runs(),
        sample_milliseconds,
        statistics,
        maximum_engine_peak_heap_bytes,
        process_memory: ProcessMemorySummary::from_measurements(baseline, &process_measurements),
    })
}

fn run_warm_hashlife_series(
    workload: &Workload,
    config: BenchmarkRunConfig,
    process_measurements: &mut Vec<ProcessMemoryUsage>,
) -> Result<Vec<BenchmarkResult>, BenchmarkError> {
    let mut engine = HashlifeEngine::from_pattern(workload.pattern())?;
    for _ in 0..config.warmup_runs() {
        engine.reset_pattern(workload.pattern())?;
        engine.advance(workload.generations());
    }

    let mut results = Vec::with_capacity(config.repeats());
    for _ in 0..config.repeats() {
        engine.reset_pattern(workload.pattern())?;
        let start = Instant::now();
        engine.advance(workload.generations());
        let elapsed = start.elapsed();
        results.push(BenchmarkResult::from_engine_report(
            EngineKind::Hashlife,
            workload.name(),
            elapsed,
            &engine.report(),
        ));
        record_process_memory(config, process_measurements);
    }
    Ok(results)
}

fn record_process_memory(config: BenchmarkRunConfig, measurements: &mut Vec<ProcessMemoryUsage>) {
    if config.sample_process_memory()
        && let Some(memory) = current_process_memory()
    {
        measurements.push(memory);
    }
}

fn ensure_consistent_samples(results: &[BenchmarkResult]) -> Result<(), BenchmarkError> {
    let first = results
        .first()
        .expect("validated repeat count guarantees a sample");
    if results.iter().skip(1).any(|result| {
        result.generations() != first.generations()
            || result.population() != first.population()
            || result.bounding_box() != first.bounding_box()
    }) {
        return Err(BenchmarkError::InconsistentSamples {
            workload: first.workload_name().to_string(),
            engine: first.engine(),
        });
    }
    Ok(())
}

pub fn benchmark_report_to_json(report: &BenchmarkReport) -> String {
    let metadata = report.metadata();
    let config = report.config();
    let machine_name = metadata
        .machine_name()
        .map_or_else(|| "null".to_string(), json_string);
    let results = report
        .results()
        .iter()
        .map(summary_to_json)
        .collect::<Vec<_>>()
        .join(",\n");
    format!(
        "{{\n\"schema_version\":2,\n\"metadata\":{{\"timestamp_unix_ms\":{},\"package_version\":{},\"rustc_version\":{},\"build_profile\":{},\"build_target\":{},\"operating_system\":{},\"architecture\":{},\"logical_cpus\":{},\"machine_name\":{},\"git_revision\":{}}},\n\"config\":{{\"repeats\":{},\"warmup_runs\":{},\"cache_mode\":{},\"sample_process_memory\":{}}},\n\"results\":[\n{}\n]\n}}",
        metadata.timestamp_unix_ms(),
        json_string(metadata.package_version()),
        json_string(metadata.rustc_version()),
        json_string(metadata.build_profile()),
        json_string(metadata.build_target()),
        json_string(metadata.operating_system()),
        json_string(metadata.architecture()),
        metadata.logical_cpus(),
        machine_name,
        json_string(metadata.git_revision()),
        config.repeats(),
        config.warmup_runs(),
        json_string(config.cache_mode().as_str()),
        config.sample_process_memory(),
        results,
    )
}

fn summary_to_json(summary: &BenchmarkSummary) -> String {
    let result = summary.representative();
    let timing = summary.statistics();
    let bbox = bounding_box_json(result.bounding_box());
    let process_memory = summary.process_memory().map_or_else(
        || "null".to_string(),
        |memory| {
            format!(
                "{{\"baseline_resident_bytes\":{},\"final_resident_bytes\":{},\"peak_resident_bytes\":{},\"maximum_private_bytes\":{},\"method\":{}}}",
                memory.baseline_resident_bytes(),
                memory.final_resident_bytes(),
                memory.peak_resident_bytes(),
                optional_usize_json(memory.maximum_private_bytes()),
                json_string(memory.method()),
            )
        },
    );
    let metrics = result
        .metrics()
        .iter()
        .map(|(key, value)| format!("{}:{}", json_string(key), json_string(value)))
        .collect::<Vec<_>>()
        .join(",");
    let samples = summary
        .sample_milliseconds()
        .iter()
        .map(|value| format!("{value:.6}"))
        .collect::<Vec<_>>()
        .join(",");
    format!(
        "{{\"engine\":{},\"workload\":{},\"generations\":{},\"population\":{},\"cache_mode\":{},\"warmup_runs\":{},\"timing_ms\":{{\"samples\":{},\"values\":[{}],\"minimum\":{:.6},\"median\":{:.6},\"mean\":{:.6},\"percentile_95\":{:.6},\"maximum\":{:.6},\"standard_deviation\":{:.6}}},\"engine_memory\":{{\"current_heap_bytes\":{},\"maximum_peak_heap_bytes\":{},\"method\":{}}},\"process_memory\":{},\"bounding_box\":{},\"metrics\":{{{}}}}}",
        json_string(result.engine().as_str()),
        json_string(result.workload_name()),
        result.generations(),
        result.population(),
        json_string(summary.cache_mode().as_str()),
        summary.warmup_runs(),
        timing.samples(),
        samples,
        timing.minimum_ms(),
        timing.median_ms(),
        timing.mean_ms(),
        timing.percentile_95_ms(),
        timing.maximum_ms(),
        timing.standard_deviation_ms(),
        result.memory().current_heap_bytes(),
        summary.maximum_engine_peak_heap_bytes(),
        json_string(result.memory().method()),
        process_memory,
        bbox,
        metrics,
    )
}

pub fn benchmark_report_to_csv(report: &BenchmarkReport) -> String {
    let mut output = String::from(
        "timestamp_unix_ms,profile,target,rustc_version,logical_cpus,cache_mode,warmup_runs,repeats,engine,workload,generations,population,min_ms,median_ms,mean_ms,p95_ms,max_ms,stddev_ms,sample_values_ms,current_heap_bytes,max_peak_heap_bytes,memory_method,process_baseline_resident_bytes,process_final_resident_bytes,process_peak_resident_bytes,process_max_private_bytes,process_memory_method,bbox_min_x,bbox_max_x,bbox_min_y,bbox_max_y,metrics",
    );
    for summary in report.results() {
        let metadata = report.metadata();
        let result = summary.representative();
        let timing = summary.statistics();
        let process = summary.process_memory();
        let bounds = result.bounding_box();
        let metrics = result
            .metrics()
            .iter()
            .map(|(key, value)| format!("{key}={value}"))
            .collect::<Vec<_>>()
            .join(";");
        let fields = vec![
            metadata.timestamp_unix_ms().to_string(),
            metadata.build_profile().to_string(),
            metadata.build_target().to_string(),
            metadata.rustc_version().to_string(),
            metadata.logical_cpus().to_string(),
            summary.cache_mode().as_str().to_string(),
            summary.warmup_runs().to_string(),
            timing.samples().to_string(),
            result.engine().as_str().to_string(),
            result.workload_name().to_string(),
            result.generations().to_string(),
            result.population().to_string(),
            format!("{:.6}", timing.minimum_ms()),
            format!("{:.6}", timing.median_ms()),
            format!("{:.6}", timing.mean_ms()),
            format!("{:.6}", timing.percentile_95_ms()),
            format!("{:.6}", timing.maximum_ms()),
            format!("{:.6}", timing.standard_deviation_ms()),
            summary
                .sample_milliseconds()
                .iter()
                .map(|value| format!("{value:.6}"))
                .collect::<Vec<_>>()
                .join(";"),
            result.memory().current_heap_bytes().to_string(),
            summary.maximum_engine_peak_heap_bytes().to_string(),
            result.memory().method().to_string(),
            process.map_or_else(String::new, |item| {
                item.baseline_resident_bytes().to_string()
            }),
            process.map_or_else(String::new, |item| item.final_resident_bytes().to_string()),
            process.map_or_else(String::new, |item| item.peak_resident_bytes().to_string()),
            process
                .and_then(ProcessMemorySummary::maximum_private_bytes)
                .map_or_else(String::new, |value| value.to_string()),
            process.map_or_else(String::new, |item| item.method().to_string()),
            bounds.map_or_else(String::new, |item| item.min_x.to_string()),
            bounds.map_or_else(String::new, |item| item.max_x.to_string()),
            bounds.map_or_else(String::new, |item| item.min_y.to_string()),
            bounds.map_or_else(String::new, |item| item.max_y.to_string()),
            metrics,
        ];
        output.push('\n');
        output.push_str(
            &fields
                .iter()
                .map(|field| escape_csv(field))
                .collect::<Vec<_>>()
                .join(","),
        );
    }
    output
}

fn bounding_box_json(bounds: Option<BoundingBox>) -> String {
    bounds.map_or_else(
        || "null".to_string(),
        |bounds| {
            format!(
                "{{\"min_x\":{},\"max_x\":{},\"min_y\":{},\"max_y\":{}}}",
                bounds.min_x, bounds.max_x, bounds.min_y, bounds.max_y
            )
        },
    )
}

fn optional_usize_json(value: Option<usize>) -> String {
    value.map_or_else(|| "null".to_string(), |value| value.to_string())
}

fn json_string(value: &str) -> String {
    let mut output = String::with_capacity(value.len() + 2);
    output.push('"');
    for character in value.chars() {
        match character {
            '"' => output.push_str("\\\""),
            '\\' => output.push_str("\\\\"),
            '\n' => output.push_str("\\n"),
            '\r' => output.push_str("\\r"),
            '\t' => output.push_str("\\t"),
            character if character.is_control() => {
                use std::fmt::Write;
                let _ = write!(output, "\\u{:04x}", character as u32);
            }
            character => output.push(character),
        }
    }
    output.push('"');
    output
}

fn escape_csv(value: &str) -> String {
    if value.contains([',', '"', '\n', '\r']) {
        format!("\"{}\"", value.replace('"', "\"\""))
    } else {
        value.to_string()
    }
}

#[cfg(test)]
mod tests {
    use super::{
        BenchmarkReport, BenchmarkRunConfig, CacheMode, benchmark_report_to_csv,
        benchmark_report_to_json, run_benchmark_series,
    };
    use crate::bench::EngineKind;
    use crate::workloads::builtin_workload;

    #[test]
    fn repeated_series_computes_ordered_statistics() {
        let workload = builtin_workload("glider-short")
            .expect("workload should exist")
            .with_overrides(Some(8), None);
        let config = BenchmarkRunConfig::new(5, 1, CacheMode::Cold, false)
            .expect("configuration should be valid");
        let summary =
            run_benchmark_series(&workload, EngineKind::Sparse, config).expect("series should run");
        let statistics = summary.statistics();

        assert_eq!(statistics.samples(), 5);
        assert_eq!(summary.sample_milliseconds().len(), 5);
        assert!(
            summary
                .sample_milliseconds()
                .iter()
                .all(|sample| sample.is_finite() && *sample >= 0.0)
        );
        assert!(statistics.minimum_ms() <= statistics.median_ms());
        assert!(statistics.median_ms() <= statistics.maximum_ms());
        assert!(statistics.percentile_95_ms() <= statistics.maximum_ms());
        assert!(statistics.standard_deviation_ms() >= 0.0);
    }

    #[test]
    fn warm_hashlife_series_reuses_the_future_cache() {
        let workload = builtin_workload("glider-short")
            .expect("workload should exist")
            .with_overrides(Some(32), None);
        let config = BenchmarkRunConfig::new(3, 1, CacheMode::Warm, false)
            .expect("configuration should be valid");
        let summary = run_benchmark_series(&workload, EngineKind::Hashlife, config)
            .expect("warm series should run");

        assert_eq!(summary.statistics().samples(), 3);
        assert_eq!(summary.cache_mode(), CacheMode::Warm);
        assert!(
            summary
                .representative()
                .metrics()
                .iter()
                .any(|(key, value)| key == "future_cache_hits" && value != "0")
        );
    }

    #[test]
    fn report_serializers_include_metadata_and_summary_schema() {
        let workload = builtin_workload("glider-short")
            .expect("workload should exist")
            .with_overrides(Some(4), None);
        let config = BenchmarkRunConfig::new(2, 0, CacheMode::Cold, true)
            .expect("configuration should be valid");
        let summary =
            run_benchmark_series(&workload, EngineKind::Sparse, config).expect("series should run");
        let report = BenchmarkReport::new(config, vec![summary]);
        let json = benchmark_report_to_json(&report);
        let csv = benchmark_report_to_csv(&report);

        assert!(json.contains("\"schema_version\":2"));
        assert!(json.contains("\"rustc_version\":"));
        assert!(json.contains("\"timing_ms\":{\"samples\":2"));
        assert!(json.contains("\"values\":["));
        assert!(csv.starts_with("timestamp_unix_ms,profile,target,rustc_version"));
        assert!(csv.contains("stddev_ms,sample_values_ms,current_heap_bytes"));
        assert!(csv.contains(",cold,0,2,sparse,glider-short,"));
    }

    #[test]
    fn zero_repeats_are_rejected() {
        let error = BenchmarkRunConfig::new(0, 0, CacheMode::Cold, false)
            .expect_err("zero repeats should fail");
        assert!(error.to_string().contains("at least 1"));
    }
}
