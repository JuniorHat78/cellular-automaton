use std::error::Error;
use std::fmt::{Display, Formatter};
use std::fs;
use std::path::{Path, PathBuf};

use crate::model::Pattern;
use crate::patterns;
use crate::rle::parse_rle;
use crate::workloads::{self, Workload};

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum BenchmarkInputError {
    UnknownSource(String),
    ReadFile { path: PathBuf, message: String },
    ParseRle { path: PathBuf, message: String },
}

impl Display for BenchmarkInputError {
    fn fmt(&self, f: &mut Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::UnknownSource(source) => write!(
                f,
                "unknown source '{source}'. Expected a named workload, built-in pattern, or existing .rle file."
            ),
            Self::ReadFile { path, message } => {
                write!(f, "failed to read RLE file {}: {message}", path.display())
            }
            Self::ParseRle { path, message } => {
                write!(f, "failed to parse RLE file {}: {message}", path.display())
            }
        }
    }
}

impl Error for BenchmarkInputError {}

pub fn resolve_pattern_source(source: &str) -> Result<Pattern, BenchmarkInputError> {
    if let Some(pattern) = patterns::builtin(source) {
        return Ok(pattern);
    }

    let path = Path::new(source);
    if !path.is_file() {
        return Err(BenchmarkInputError::UnknownSource(source.to_string()));
    }

    let text = fs::read_to_string(path).map_err(|error| BenchmarkInputError::ReadFile {
        path: path.to_path_buf(),
        message: error.to_string(),
    })?;
    let fallback_name = path
        .file_stem()
        .and_then(|stem| stem.to_str())
        .unwrap_or("pattern");

    parse_rle(&text, fallback_name).map_err(|error| BenchmarkInputError::ParseRle {
        path: path.to_path_buf(),
        message: error.to_string(),
    })
}

pub fn resolve_workload_source(
    source: &str,
    generations: Option<u64>,
    dense_padding: Option<usize>,
) -> Result<Workload, BenchmarkInputError> {
    if let Some(workload) = workloads::workload(source) {
        return Ok(workload.with_overrides(generations, dense_padding));
    }

    let path = Path::new(source);
    let is_file = path.is_file();
    let pattern = resolve_pattern_source(source)?;
    let description = if is_file {
        format!("Imported from {}", path.display())
    } else {
        format!("Ad hoc benchmark sourced from pattern {}", pattern.name())
    };

    Ok(Workload::from_pattern(
        pattern,
        generations.unwrap_or(workloads::DEFAULT_IMPORTED_WORKLOAD_GENERATIONS),
        dense_padding.unwrap_or(workloads::DEFAULT_IMPORTED_WORKLOAD_DENSE_PADDING),
        description,
    ))
}

#[cfg(test)]
mod tests {
    use std::fs;
    use std::time::{SystemTime, UNIX_EPOCH};

    use super::{BenchmarkInputError, resolve_pattern_source, resolve_workload_source};

    fn temporary_rle_path(label: &str) -> std::path::PathBuf {
        let nonce = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .expect("clock should be after epoch")
            .as_nanos();
        std::env::temp_dir().join(format!("life-core-{label}-{nonce}.rle"))
    }

    #[test]
    fn resolves_named_generated_and_corpus_workloads() {
        let generated = resolve_workload_source("glider-short", None, None)
            .expect("generated workload should resolve");
        let corpus = resolve_workload_source("pulsar_rle", None, None)
            .expect("corpus workload should resolve");

        assert_eq!(generated.name(), "glider-short");
        assert_eq!(corpus.name(), "pulsar-rle");
        assert_eq!(corpus.pattern().population(), 48);
    }

    #[test]
    fn resolves_file_backed_workloads_without_cli_code() {
        let path = temporary_rle_path("valid");
        fs::write(&path, "#N file-glider\nx = 3, y = 3\nbob$2bo$3o!")
            .expect("temporary RLE should be written");

        let workload = resolve_workload_source(
            path.to_str().expect("temporary path should be UTF-8"),
            Some(12),
            Some(18),
        )
        .expect("file-backed workload should resolve");

        let _ = fs::remove_file(&path);
        assert_eq!(workload.name(), "file-glider");
        assert_eq!(workload.generations(), 12);
        assert_eq!(workload.dense_padding(), 18);
    }

    #[test]
    fn preserves_typed_parse_failures() {
        let path = temporary_rle_path("invalid");
        fs::write(&path, "not RLE").expect("temporary RLE should be written");

        let error = resolve_pattern_source(path.to_str().expect("path should be UTF-8"))
            .expect_err("invalid RLE should fail");
        let _ = fs::remove_file(&path);

        assert!(matches!(error, BenchmarkInputError::ParseRle { .. }));
    }
}
