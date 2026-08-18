use std::collections::BTreeSet;
use std::env;
use std::fs;
use std::path::Path;
use std::process::ExitCode;
use std::time::Duration;

use life_core::bench::EngineKind;
use life_core::patterns;
use life_core::workloads;
use life_core::{
    BenchmarkReport, BenchmarkResult, BenchmarkRunConfig, BenchmarkSummary, BoundingBox, CacheMode,
    Cell, DenseEngine, Engine, HashlifeEngine, HashlifeStats, SparseEngine, SparseEngineStats,
    WorkloadCategory, benchmark_report_to_csv, benchmark_report_to_json, benchmark_results_to_csv,
    benchmark_results_to_json, compare_all_engines, resolve_pattern_source,
    resolve_workload_source, run_all_workload_benchmarks, run_benchmark_series,
    run_workload_benchmark, serialize_rle,
};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum ReportFormat {
    Plain,
    Csv,
    Json,
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct BenchOptions {
    engine_filter: Option<EngineKind>,
    report_format: ReportFormat,
    output_path: Option<String>,
    generations: Option<u64>,
    dense_padding: Option<usize>,
    repeats: usize,
    warmup_runs: usize,
    cache_mode: CacheMode,
    sample_process_memory: bool,
    session_requested: bool,
}

fn main() -> ExitCode {
    match run() {
        Ok(()) => ExitCode::SUCCESS,
        Err(message) => {
            eprintln!("{message}");
            ExitCode::FAILURE
        }
    }
}

struct SimulationOutcome {
    snapshot: life_core::Universe,
    sparse_stats: Option<SparseEngineStats>,
    hashlife_stats: Option<HashlifeStats>,
}

fn run() -> Result<(), String> {
    let mut args = env::args().skip(1);

    let Some(first) = args.next() else {
        print_usage();
        return Ok(());
    };

    match first.as_str() {
        "--list" | "list" => {
            if matches!(args.next().as_deref(), Some("workloads")) {
                print_builtin_workloads();
            } else {
                print_builtin_patterns();
            }
            return Ok(());
        }
        "compare" => {
            let pattern_source = args
                .next()
                .ok_or_else(|| "compare requires a pattern name or .rle path".to_string())?;
            let steps = parse_or_default(args.next().as_deref(), 32, "steps")?;
            let padding = parse_or_default(args.next().as_deref(), 24, "padding")?;

            let pattern =
                resolve_pattern_source(&pattern_source).map_err(|error| error.to_string())?;
            let result = compare_all_engines(&pattern, steps, padding)
                .map_err(|err| format!("comparison failed: {err}"))?;

            print_comparison_result(pattern.name(), &result);
            return Ok(());
        }
        "rle" => {
            let pattern_source = args
                .next()
                .ok_or_else(|| "rle requires a pattern name or .rle path".to_string())?;
            let output_path = match args.next().as_deref() {
                Some("--output") => args.next(),
                Some(unexpected) => return Err(format!("unexpected rle option '{unexpected}'")),
                None => None,
            };

            let pattern =
                resolve_pattern_source(&pattern_source).map_err(|error| error.to_string())?;
            let encoded = serialize_rle(&pattern);

            if let Some(path) = output_path {
                write_report(&path, &encoded)?;
                println!("wrote RLE for {} to {}", pattern.name(), path);
            } else {
                println!("{encoded}");
            }

            return Ok(());
        }
        "bench" => {
            let Some(workload_selector) = args.next() else {
                print_builtin_workloads();
                return Ok(());
            };

            if matches!(workload_selector.as_str(), "--list" | "list") {
                print_builtin_workloads();
                return Ok(());
            }

            let options = args.collect::<Vec<_>>();
            let bench_options = parse_bench_options(&options)?;

            let workload_sources = if workload_selector == "all" {
                workloads::all_workloads()
                    .into_iter()
                    .map(|workload| workload.name().to_string())
                    .collect::<Vec<_>>()
            } else if workload_selector == "huge" {
                workloads::huge_jump_workloads()
                    .into_iter()
                    .map(|workload| workload.name().to_string())
                    .collect::<Vec<_>>()
            } else {
                vec![workload_selector.clone()]
            };

            if bench_options.session_requested {
                return run_benchmark_session_command(
                    &workload_selector,
                    &workload_sources,
                    &bench_options,
                );
            }

            let mut rows = Vec::new();

            for workload_source in workload_sources {
                let workload = resolve_workload_source(
                    &workload_source,
                    bench_options.generations,
                    bench_options.dense_padding,
                )
                .map_err(|error| error.to_string())?;

                let engine_filter =
                    effective_engine_filter(&workload, bench_options.engine_filter)?;
                let results = match engine_filter {
                    Some(engine_kind) => {
                        vec![
                            run_workload_benchmark(&workload, engine_kind)
                                .map_err(|err| format!("benchmark failed: {err}"))?,
                        ]
                    }
                    None => run_all_workload_benchmarks(&workload)
                        .map_err(|err| format!("benchmark failed: {err}"))?,
                };

                rows.extend(results);
            }

            if let Some(output_path) = &bench_options.output_path {
                let payload = render_benchmark_results(&rows, bench_options.report_format);
                write_report(output_path, &payload)?;
                println!(
                    "wrote {} benchmark rows to {} ({})",
                    rows.len(),
                    output_path,
                    bench_options.report_format.as_str(),
                );
            } else {
                match bench_options.report_format {
                    ReportFormat::Plain => {
                        if workload_selector == "all" {
                            print_benchmark_results("all", &rows);
                        } else {
                            print_benchmark_results(&workload_selector, &rows);
                        }
                    }
                    ReportFormat::Csv => {
                        print_benchmark_results_csv(&rows);
                    }
                    ReportFormat::Json => {
                        print_benchmark_results_json(&rows);
                    }
                }
            }
            return Ok(());
        }
        _ => {}
    }

    let (engine_kind, pattern_name, mut rest) = match EngineKind::parse(&first) {
        Some(engine_kind) => {
            let pattern_name = args.next().ok_or_else(|| {
                format!(
                    "{} simulation requires a built-in pattern name",
                    engine_kind.as_str()
                )
            })?;
            (engine_kind, pattern_name, args)
        }
        None => (EngineKind::Dense, first, args),
    };

    let steps = parse_or_default(rest.next().as_deref(), 4, "steps")?;
    let padding = parse_or_default(rest.next().as_deref(), 6, "padding")?;

    let pattern = resolve_pattern_source(&pattern_name).map_err(|error| error.to_string())?;

    let outcome = run_simulation(engine_kind, &pattern, steps, padding)?;
    print_snapshot(engine_kind.as_str(), pattern.name(), &outcome);

    Ok(())
}

fn parse_or_default<T>(value: Option<&str>, default: T, label: &str) -> Result<T, String>
where
    T: std::str::FromStr,
    T::Err: std::fmt::Display,
{
    match value {
        Some(raw) => raw
            .parse::<T>()
            .map_err(|err| format!("invalid {label} value '{raw}': {err}")),
        None => Ok(default),
    }
}

fn print_usage() {
    println!("Usage:");
    println!("  cargo run -p life-cli -- --list");
    println!("  cargo run -p life-cli -- --list workloads");
    println!("  cargo run -p life-cli -- <pattern> [steps] [padding]");
    println!("  cargo run -p life-cli -- <dense|sparse|hashlife> <pattern> [steps] [padding]");
    println!("  cargo run -p life-cli -- compare <pattern> [steps] [padding]");
    println!("  cargo run -p life-cli -- rle <pattern|file.rle> [--output <path>]");
    println!("  cargo run -p life-cli -- bench --list");
    println!(
        "  cargo run -p life-cli -- bench <workload|pattern|file.rle> [dense|sparse|hashlife]"
    );
    println!(
        "  cargo run -p life-cli -- bench <workload|pattern|file.rle> [dense|sparse|hashlife] [--steps N] [--padding N]"
    );
    println!(
        "  cargo run -p life-cli -- bench all [dense|sparse|hashlife] [--steps N] [--padding N] [--csv]"
    );
    println!(
        "  cargo run -p life-cli -- bench <workload|pattern|file.rle|all> [dense|sparse|hashlife] [--steps N] [--padding N] [--csv|--json] [--output <path>]"
    );
    println!(
        "  cargo run -p life-cli -- bench <source|all> [engine] --repeat N [--warmup N] [--cache cold|warm] [--process-memory] [--csv|--json]"
    );
    println!(
        "  cargo run --release -p life-cli -- bench huge [hashlife] [--repeat N] [--cache cold|warm] [--process-memory] [--csv|--json]"
    );
    println!();
    print_builtin_patterns();
    println!();
    print_builtin_workloads();
}

fn print_builtin_patterns() {
    println!("Built-in patterns:");
    for name in patterns::builtin_names() {
        println!("  {name}");
    }
}

fn print_builtin_workloads() {
    println!("Named workloads:");
    for workload in workloads::named_workloads() {
        let category = match workload.category() {
            WorkloadCategory::Standard => "standard",
            WorkloadCategory::HugeJump => "huge/hashlife-only",
        };
        println!(
            "  {} [{}]: {}",
            workload.name(),
            category,
            workload.description()
        );
    }
}

fn parse_engine_kind(value: &str) -> Result<EngineKind, String> {
    EngineKind::parse(value).ok_or_else(|| {
        format!("unknown engine '{value}'. Expected 'dense', 'sparse', or 'hashlife'.")
    })
}

fn run_simulation(
    engine_kind: EngineKind,
    pattern: &life_core::Pattern,
    steps: u64,
    padding: usize,
) -> Result<SimulationOutcome, String> {
    match engine_kind {
        EngineKind::Dense => {
            let mut engine = DenseEngine::from_pattern(pattern, padding)
                .map_err(|err| format!("setup failed: {err}"))?;
            engine.advance(steps);
            Ok(SimulationOutcome {
                snapshot: engine.snapshot(),
                sparse_stats: None,
                hashlife_stats: None,
            })
        }
        EngineKind::Sparse => {
            let mut engine = SparseEngine::from_pattern(pattern);
            engine.advance(steps);
            Ok(SimulationOutcome {
                snapshot: engine.snapshot(),
                sparse_stats: Some(engine.stats().clone()),
                hashlife_stats: None,
            })
        }
        EngineKind::Hashlife => {
            let mut engine = HashlifeEngine::from_pattern(pattern)
                .map_err(|error| format!("setup failed: {error}"))?;
            engine.advance(steps);
            Ok(SimulationOutcome {
                snapshot: engine.snapshot(),
                sparse_stats: None,
                hashlife_stats: Some(engine.stats()),
            })
        }
    }
}

fn print_snapshot(engine_name: &str, pattern_name: &str, outcome: &SimulationOutcome) {
    let snapshot = &outcome.snapshot;
    println!("engine: {engine_name}");
    println!("pattern: {pattern_name}");
    println!("generation: {}", snapshot.generation());
    println!("population: {}", snapshot.population());

    match snapshot.bounding_box() {
        Some(bounds) => {
            println!(
                "bbox: x={}..{}, y={}..{}",
                bounds.min_x, bounds.max_x, bounds.min_y, bounds.max_y
            );
            if let Some(stats) = &outcome.sparse_stats {
                println!(
                    "stats: candidates={} births={} survivals={} deaths={} max_candidates={} max_population={}",
                    stats.last_candidate_cells,
                    stats.last_births,
                    stats.last_survivals,
                    stats.last_deaths,
                    stats.max_candidate_cells,
                    stats.max_population,
                );
            }
            if let Some(stats) = &outcome.hashlife_stats {
                println!(
                    "stats: nodes={} intern_hits={} future_hits={} future_misses={} jumps={} jumped_generations={} fallback_generations={} root_level={}",
                    stats.unique_nodes,
                    stats.intern_hits,
                    stats.future_cache_hits,
                    stats.future_cache_misses,
                    stats.hashlife_jumps,
                    stats.jumped_generations,
                    stats.fallback_generations,
                    stats.root_level,
                );
            }
            println!();
            println!("{}", render_cells(&snapshot.live_cells(), bounds.expand(1)));
        }
        None => {
            println!("bbox: empty");
            if let Some(stats) = &outcome.sparse_stats {
                println!(
                    "stats: candidates={} births={} survivals={} deaths={} max_candidates={} max_population={}",
                    stats.last_candidate_cells,
                    stats.last_births,
                    stats.last_survivals,
                    stats.last_deaths,
                    stats.max_candidate_cells,
                    stats.max_population,
                );
            }
            if let Some(stats) = &outcome.hashlife_stats {
                println!(
                    "stats: nodes={} intern_hits={} future_hits={} future_misses={} jumps={} jumped_generations={} fallback_generations={} root_level={}",
                    stats.unique_nodes,
                    stats.intern_hits,
                    stats.future_cache_hits,
                    stats.future_cache_misses,
                    stats.hashlife_jumps,
                    stats.jumped_generations,
                    stats.fallback_generations,
                    stats.root_level,
                );
            }
        }
    }
}

fn print_comparison_result(pattern_name: &str, result: &life_core::AllEngineComparisonResult) {
    println!("pattern: {pattern_name}");
    println!("generation: {}", result.generations());
    println!("match: {}", if result.matches() { "yes" } else { "no" });
    println!("dense population: {}", result.dense().population());
    println!("sparse population: {}", result.sparse().population());
    println!("hashlife population: {}", result.hashlife().population());
}

fn print_benchmark_results(workload_name: &str, results: &[BenchmarkResult]) {
    println!("workload: {workload_name}");

    for result in results {
        println!(
            "{} [{}]: gen={} pop={} elapsed={} heap={} peak_heap={} memory_method={} bbox={} metrics={}",
            result.engine().as_str(),
            result.workload_name(),
            result.generations(),
            result.population(),
            format_duration(result.elapsed()),
            format_bytes(result.memory().current_heap_bytes()),
            format_bytes(result.memory().peak_heap_bytes()),
            result.memory().method(),
            format_bbox(result.bounding_box()),
            format_metrics(result.metrics()),
        );
    }
}

fn print_benchmark_results_csv(results: &[BenchmarkResult]) {
    println!("{}", benchmark_results_to_csv(results));
}

fn print_benchmark_results_json(results: &[BenchmarkResult]) {
    println!("{}", benchmark_results_to_json(results));
}

fn format_duration(duration: Duration) -> String {
    format!("{:.3} ms", duration.as_secs_f64() * 1000.0)
}

fn format_bytes(bytes: usize) -> String {
    const KIB: f64 = 1024.0;
    const MIB: f64 = 1024.0 * KIB;
    if bytes >= 1024 * 1024 {
        format!("{:.2} MiB", bytes as f64 / MIB)
    } else if bytes >= 1024 {
        format!("{:.2} KiB", bytes as f64 / KIB)
    } else {
        format!("{bytes} B")
    }
}

fn format_bbox(bounds: Option<BoundingBox>) -> String {
    match bounds {
        Some(bounds) => format!(
            "x={}..{}, y={}..{}",
            bounds.min_x, bounds.max_x, bounds.min_y, bounds.max_y
        ),
        None => "empty".to_string(),
    }
}

fn render_cells(cells: &[Cell], bounds: BoundingBox) -> String {
    let live = cells.iter().copied().collect::<BTreeSet<_>>();
    let mut output = String::new();

    for y in bounds.min_y..=bounds.max_y {
        for x in bounds.min_x..=bounds.max_x {
            let glyph = if live.contains(&Cell::new(x, y)) {
                '#'
            } else {
                '.'
            };
            output.push(glyph);
        }

        if y != bounds.max_y {
            output.push('\n');
        }
    }

    output
}

fn run_benchmark_session_command(
    workload_selector: &str,
    workload_sources: &[String],
    options: &BenchOptions,
) -> Result<(), String> {
    let config = BenchmarkRunConfig::new(
        options.repeats,
        options.warmup_runs,
        options.cache_mode,
        options.sample_process_memory,
    )
    .map_err(|error| error.to_string())?;
    let mut summaries = Vec::new();

    for source in workload_sources {
        let workload = resolve_workload_source(source, options.generations, options.dense_padding)
            .map_err(|error| error.to_string())?;
        let engine_filter = effective_engine_filter(&workload, options.engine_filter)?;
        let engine_kinds =
            engine_filter.map_or_else(|| EngineKind::all().to_vec(), |engine| vec![engine]);
        for engine_kind in &engine_kinds {
            summaries.push(
                run_benchmark_series(&workload, *engine_kind, config)
                    .map_err(|error| format!("benchmark series failed: {error}"))?,
            );
        }
    }

    let report = BenchmarkReport::new(config, summaries);
    if let Some(output_path) = &options.output_path {
        let payload = render_benchmark_report(&report, options.report_format);
        write_report(output_path, &payload)?;
        println!(
            "wrote {} benchmark summary rows to {} ({})",
            report.results().len(),
            output_path,
            options.report_format.as_str(),
        );
    } else {
        match options.report_format {
            ReportFormat::Plain => print_benchmark_summaries(workload_selector, report.results()),
            ReportFormat::Csv => println!("{}", benchmark_report_to_csv(&report)),
            ReportFormat::Json => println!("{}", benchmark_report_to_json(&report)),
        }
    }
    Ok(())
}

fn effective_engine_filter(
    workload: &life_core::Workload,
    requested: Option<EngineKind>,
) -> Result<Option<EngineKind>, String> {
    if workload.category() != WorkloadCategory::HugeJump {
        return Ok(requested);
    }
    match requested {
        None | Some(EngineKind::Hashlife) => Ok(Some(EngineKind::Hashlife)),
        Some(engine) => Err(format!(
            "huge-jump workload '{}' is protected from impractical {} stepping; select Hashlife, or benchmark an ordinary source with a tractable generation count",
            workload.name(),
            engine.as_str()
        )),
    }
}

fn print_benchmark_summaries(workload_selector: &str, summaries: &[BenchmarkSummary]) {
    println!("workload: {workload_selector}");
    for summary in summaries {
        let result = summary.representative();
        let timing = summary.statistics();
        println!(
            "{} [{}]: gen={} pop={} cache={} samples={} warmups={} min={:.3} ms median={:.3} ms mean={:.3} ms p95={:.3} ms max={:.3} ms stddev={:.3} ms engine_peak={} process_peak={} bbox={} metrics={}",
            result.engine().as_str(),
            result.workload_name(),
            result.generations(),
            result.population(),
            summary.cache_mode().as_str(),
            timing.samples(),
            summary.warmup_runs(),
            timing.minimum_ms(),
            timing.median_ms(),
            timing.mean_ms(),
            timing.percentile_95_ms(),
            timing.maximum_ms(),
            timing.standard_deviation_ms(),
            format_bytes(summary.maximum_engine_peak_heap_bytes()),
            summary.process_memory().map_or_else(
                || "not sampled".to_string(),
                |memory| format_bytes(memory.peak_resident_bytes()),
            ),
            format_bbox(result.bounding_box()),
            format_metrics(result.metrics()),
        );
    }
}

fn parse_bench_options(options: &[String]) -> Result<BenchOptions, String> {
    let mut engine_filter = None;
    let mut explicit_format = None;
    let mut output_path = None;
    let mut generations = None;
    let mut dense_padding = None;
    let mut repeats = None;
    let mut warmup_runs = None;
    let mut cache_mode = None;
    let mut sample_process_memory = false;
    let mut session_requested = false;
    let mut index = 0;

    while index < options.len() {
        match options[index].as_str() {
            "dense" | "sparse" | "hashlife" => {
                let engine_kind = parse_engine_kind(&options[index])?;
                if engine_filter.replace(engine_kind).is_some() {
                    return Err("engine filter specified more than once".to_string());
                }
                index += 1;
            }
            "--csv" => {
                if explicit_format.replace(ReportFormat::Csv).is_some() {
                    return Err("report format specified more than once".to_string());
                }
                index += 1;
            }
            "--json" => {
                if explicit_format.replace(ReportFormat::Json).is_some() {
                    return Err("report format specified more than once".to_string());
                }
                index += 1;
            }
            "--steps" => {
                let value = parse_required_option_value::<u64>(options, index + 1, "--steps")?;
                if generations.replace(value).is_some() {
                    return Err("generation override specified more than once".to_string());
                }
                index += 2;
            }
            "--padding" => {
                let value = parse_required_option_value::<usize>(options, index + 1, "--padding")?;
                if dense_padding.replace(value).is_some() {
                    return Err("padding override specified more than once".to_string());
                }
                index += 2;
            }
            "--output" => {
                let path = options
                    .get(index + 1)
                    .ok_or_else(|| "--output requires a path".to_string())?;
                if output_path.replace(path.clone()).is_some() {
                    return Err("output path specified more than once".to_string());
                }
                index += 2;
            }
            "--repeat" => {
                let value = parse_required_option_value::<usize>(options, index + 1, "--repeat")?;
                if value == 0 {
                    return Err("--repeat must be at least 1".to_string());
                }
                if repeats.replace(value).is_some() {
                    return Err("repeat count specified more than once".to_string());
                }
                session_requested = true;
                index += 2;
            }
            "--warmup" => {
                let value = parse_required_option_value::<usize>(options, index + 1, "--warmup")?;
                if warmup_runs.replace(value).is_some() {
                    return Err("warmup count specified more than once".to_string());
                }
                session_requested = true;
                index += 2;
            }
            "--cache" => {
                let value = options
                    .get(index + 1)
                    .ok_or_else(|| "--cache requires 'cold' or 'warm'".to_string())?;
                let value = CacheMode::parse(value).ok_or_else(|| {
                    format!("invalid cache mode '{value}'. Expected 'cold' or 'warm'.")
                })?;
                if cache_mode.replace(value).is_some() {
                    return Err("cache mode specified more than once".to_string());
                }
                session_requested = true;
                index += 2;
            }
            "--process-memory" => {
                if sample_process_memory {
                    return Err("--process-memory specified more than once".to_string());
                }
                sample_process_memory = true;
                session_requested = true;
                index += 1;
            }
            unknown => {
                return Err(format!("unknown bench option '{unknown}'"));
            }
        }
    }

    let report_format = match (explicit_format, output_path.as_deref()) {
        (Some(format), _) => format,
        (None, Some(path)) => infer_report_format(path),
        (None, None) => ReportFormat::Plain,
    };

    let cache_mode = cache_mode.unwrap_or(CacheMode::Cold);
    let warmup_runs = warmup_runs.unwrap_or(usize::from(cache_mode == CacheMode::Warm));

    Ok(BenchOptions {
        engine_filter,
        report_format,
        output_path,
        generations,
        dense_padding,
        repeats: repeats.unwrap_or(1),
        warmup_runs,
        cache_mode,
        sample_process_memory,
        session_requested,
    })
}

fn parse_required_option_value<T>(
    options: &[String],
    value_index: usize,
    option_name: &str,
) -> Result<T, String>
where
    T: std::str::FromStr,
    T::Err: std::fmt::Display,
{
    let raw = options
        .get(value_index)
        .ok_or_else(|| format!("{option_name} requires a value"))?;

    raw.parse::<T>()
        .map_err(|err| format!("invalid value for {option_name} ('{raw}'): {err}"))
}

fn infer_report_format(path: &str) -> ReportFormat {
    match Path::new(path)
        .extension()
        .and_then(|extension| extension.to_str())
    {
        Some("json") => ReportFormat::Json,
        Some("csv") => ReportFormat::Csv,
        _ => ReportFormat::Csv,
    }
}

fn render_benchmark_results(results: &[BenchmarkResult], format: ReportFormat) -> String {
    match format {
        ReportFormat::Plain | ReportFormat::Csv => benchmark_results_to_csv(results),
        ReportFormat::Json => benchmark_results_to_json(results),
    }
}

fn render_benchmark_report(report: &BenchmarkReport, format: ReportFormat) -> String {
    match format {
        ReportFormat::Plain | ReportFormat::Csv => benchmark_report_to_csv(report),
        ReportFormat::Json => benchmark_report_to_json(report),
    }
}

fn write_report(path: &str, payload: &str) -> Result<(), String> {
    let path = Path::new(path);
    if let Some(parent) = path.parent()
        && !parent.as_os_str().is_empty()
    {
        fs::create_dir_all(parent).map_err(|err| {
            format!(
                "failed to create report directory {}: {err}",
                parent.display()
            )
        })?;
    }

    fs::write(path, payload)
        .map_err(|err| format!("failed to write report to {}: {err}", path.display()))
}

fn format_metrics(metrics: &[(String, String)]) -> String {
    if metrics.is_empty() {
        "none".to_string()
    } else {
        metrics
            .iter()
            .map(|(key, value)| format!("{key}={value}"))
            .collect::<Vec<_>>()
            .join(";")
    }
}

impl ReportFormat {
    fn as_str(self) -> &'static str {
        match self {
            Self::Plain => "plain",
            Self::Csv => "csv",
            Self::Json => "json",
        }
    }
}

#[cfg(test)]
mod tests {
    use std::time::{SystemTime, UNIX_EPOCH};

    use life_core::bench::EngineKind;

    use super::{
        BenchOptions, CacheMode, ReportFormat, effective_engine_filter, parse_bench_options,
        resolve_workload_source, write_report,
    };

    #[test]
    fn resolve_workload_source_accepts_rle_files() {
        let timestamp = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .expect("time should move forward")
            .as_nanos();
        let path = std::env::temp_dir().join(format!("life-cli-workload-{timestamp}.rle"));
        let rle = "#N glider\nx = 3, y = 3, rule = B3/S23\nbob$2bo$3o!\n";
        write_report(path.to_str().expect("temp path should be utf-8"), rle)
            .expect("test RLE should be written");

        let workload = resolve_workload_source(
            path.to_str().expect("temp path should be utf-8"),
            None,
            None,
        )
        .expect("RLE workload should resolve");

        assert_eq!(workload.name(), "glider");
        assert_eq!(workload.generations(), 64);
        assert_eq!(workload.dense_padding(), 32);

        let _ = std::fs::remove_file(path);
    }

    #[test]
    fn resolve_workload_source_accepts_builtin_pattern_names() {
        let workload = resolve_workload_source("glider", None, None)
            .expect("built-in pattern workload should resolve");

        assert_eq!(workload.name(), "glider");
        assert_eq!(
            workload.description(),
            "Ad hoc benchmark sourced from pattern glider"
        );
        assert_eq!(workload.generations(), 64);
        assert_eq!(workload.dense_padding(), 32);
    }

    #[test]
    fn resolve_workload_source_applies_generation_and_padding_overrides() {
        let workload = resolve_workload_source("glider-short", Some(12), Some(18))
            .expect("built-in workload should resolve");

        assert_eq!(workload.name(), "glider-short");
        assert_eq!(workload.generations(), 12);
        assert_eq!(workload.dense_padding(), 18);
    }

    #[test]
    fn resolve_workload_source_rejects_unknown_sources() {
        let error = resolve_workload_source("does-not-exist", None, None)
            .expect_err("unknown sources should fail");

        assert!(error.to_string().contains("unknown source"));
    }

    #[test]
    fn resolve_workload_source_reports_malformed_rle_files() {
        let timestamp = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .expect("time should move forward")
            .as_nanos();
        let path = std::env::temp_dir().join(format!("life-cli-bad-workload-{timestamp}.rle"));
        write_report(
            path.to_str().expect("temp path should be utf-8"),
            "x = 3, y = 3, rule = B36/S23\nbob$2bo$3o!\n",
        )
        .expect("bad test RLE should be written");

        let error = resolve_workload_source(
            path.to_str().expect("temp path should be utf-8"),
            None,
            None,
        )
        .expect_err("malformed RLE workload should fail");

        assert!(error.to_string().contains("failed to parse RLE file"));
        assert!(error.to_string().contains("unsupported RLE rule"));

        let _ = std::fs::remove_file(path);
    }

    #[test]
    fn parse_bench_options_supports_engine_output_and_workload_overrides() {
        let options = parse_bench_options(&[
            "sparse".to_string(),
            "--steps".to_string(),
            "128".to_string(),
            "--padding".to_string(),
            "48".to_string(),
            "--json".to_string(),
            "--output".to_string(),
            "reports/bench/glider.json".to_string(),
        ])
        .expect("bench options should parse");

        assert_eq!(
            options,
            BenchOptions {
                engine_filter: Some(EngineKind::Sparse),
                report_format: ReportFormat::Json,
                output_path: Some("reports/bench/glider.json".to_string()),
                generations: Some(128),
                dense_padding: Some(48),
                repeats: 1,
                warmup_runs: 0,
                cache_mode: CacheMode::Cold,
                sample_process_memory: false,
                session_requested: false,
            }
        );
    }

    #[test]
    fn parse_bench_options_rejects_duplicate_engine_filters() {
        let error = parse_bench_options(&["dense".to_string(), "sparse".to_string()])
            .expect_err("duplicate engine filters should fail");

        assert_eq!(error, "engine filter specified more than once");
    }

    #[test]
    fn parse_bench_options_rejects_duplicate_steps() {
        let error = parse_bench_options(&[
            "--steps".to_string(),
            "16".to_string(),
            "--steps".to_string(),
            "32".to_string(),
        ])
        .expect_err("duplicate steps should fail");

        assert_eq!(error, "generation override specified more than once");
    }

    #[test]
    fn parse_bench_options_rejects_missing_padding_value() {
        let error = parse_bench_options(&["--padding".to_string()])
            .expect_err("missing padding value should fail");

        assert_eq!(error, "--padding requires a value");
    }

    #[test]
    fn parse_bench_options_rejects_invalid_step_values() {
        let error = parse_bench_options(&["--steps".to_string(), "nope".to_string()])
            .expect_err("invalid steps should fail");

        assert!(error.contains("invalid value for --steps"));
    }

    #[test]
    fn parse_bench_options_infers_json_from_output_path() {
        let options = parse_bench_options(&[
            "--output".to_string(),
            "reports/bench/inferred.json".to_string(),
        ])
        .expect("output-only bench options should parse");

        assert_eq!(
            options,
            BenchOptions {
                engine_filter: None,
                report_format: ReportFormat::Json,
                output_path: Some("reports/bench/inferred.json".to_string()),
                generations: None,
                dense_padding: None,
                repeats: 1,
                warmup_runs: 0,
                cache_mode: CacheMode::Cold,
                sample_process_memory: false,
                session_requested: false,
            }
        );
    }

    #[test]
    fn parse_bench_options_supports_repeated_warm_memory_sessions() {
        let options = parse_bench_options(&[
            "hashlife".to_string(),
            "--repeat".to_string(),
            "7".to_string(),
            "--cache".to_string(),
            "warm".to_string(),
            "--process-memory".to_string(),
        ])
        .expect("session options should parse");

        assert_eq!(options.engine_filter, Some(EngineKind::Hashlife));
        assert_eq!(options.repeats, 7);
        assert_eq!(options.warmup_runs, 1);
        assert_eq!(options.cache_mode, CacheMode::Warm);
        assert!(options.sample_process_memory);
        assert!(options.session_requested);
    }

    #[test]
    fn huge_jump_workloads_default_to_hashlife_and_reject_stepwise_engines() {
        let workload = life_core::huge_jump_workloads()
            .into_iter()
            .next()
            .expect("huge-jump suite should not be empty");

        assert_eq!(
            effective_engine_filter(&workload, None).expect("default should be safe"),
            Some(EngineKind::Hashlife)
        );
        assert_eq!(
            effective_engine_filter(&workload, Some(EngineKind::Hashlife))
                .expect("Hashlife should be accepted"),
            Some(EngineKind::Hashlife)
        );
        let error = effective_engine_filter(&workload, Some(EngineKind::Sparse))
            .expect_err("sparse stepping should be protected");
        assert!(error.contains("protected from impractical sparse stepping"));
    }
}
