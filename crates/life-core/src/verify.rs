use std::error::Error;
use std::fmt::{Display, Formatter};

use crate::engine::{DenseEngine, DenseEngineError, Engine, SparseEngine};
use crate::hashlife::{HashlifeEngine, HashlifeError};
use crate::model::{Pattern, Universe};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ComparisonResult {
    generations: u64,
    dense: Universe,
    sparse: Universe,
}

#[derive(Debug)]
pub enum VerificationError {
    Dense(DenseEngineError),
    Hashlife(HashlifeError),
}

impl Display for VerificationError {
    fn fmt(&self, f: &mut Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Dense(error) => Display::fmt(error, f),
            Self::Hashlife(error) => Display::fmt(error, f),
        }
    }
}

impl Error for VerificationError {
    fn source(&self) -> Option<&(dyn Error + 'static)> {
        match self {
            Self::Dense(error) => Some(error),
            Self::Hashlife(error) => Some(error),
        }
    }
}

impl From<DenseEngineError> for VerificationError {
    fn from(error: DenseEngineError) -> Self {
        Self::Dense(error)
    }
}

impl From<HashlifeError> for VerificationError {
    fn from(error: HashlifeError) -> Self {
        Self::Hashlife(error)
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AllEngineComparisonResult {
    generations: u64,
    dense: Universe,
    sparse: Universe,
    hashlife: Universe,
}

impl AllEngineComparisonResult {
    pub fn generations(&self) -> u64 {
        self.generations
    }

    pub fn dense(&self) -> &Universe {
        &self.dense
    }

    pub fn sparse(&self) -> &Universe {
        &self.sparse
    }

    pub fn hashlife(&self) -> &Universe {
        &self.hashlife
    }

    pub fn matches(&self) -> bool {
        self.dense == self.sparse && self.sparse == self.hashlife
    }
}

impl ComparisonResult {
    pub fn new(generations: u64, dense: Universe, sparse: Universe) -> Self {
        Self {
            generations,
            dense,
            sparse,
        }
    }

    pub fn generations(&self) -> u64 {
        self.generations
    }

    pub fn dense(&self) -> &Universe {
        &self.dense
    }

    pub fn sparse(&self) -> &Universe {
        &self.sparse
    }

    pub fn matches(&self) -> bool {
        self.dense == self.sparse
    }
}

pub fn compare_dense_and_sparse(
    pattern: &Pattern,
    generations: u64,
    dense_padding: usize,
) -> Result<ComparisonResult, DenseEngineError> {
    let mut dense = DenseEngine::from_pattern(pattern, dense_padding)?;
    let mut sparse = SparseEngine::from_pattern(pattern);

    dense.advance(generations);
    sparse.advance(generations);

    Ok(ComparisonResult::new(
        generations,
        dense.snapshot(),
        sparse.snapshot(),
    ))
}

pub fn compare_all_engines(
    pattern: &Pattern,
    generations: u64,
    dense_padding: usize,
) -> Result<AllEngineComparisonResult, VerificationError> {
    let mut dense = DenseEngine::from_pattern(pattern, dense_padding)?;
    let mut sparse = SparseEngine::from_pattern(pattern);
    let mut hashlife = HashlifeEngine::from_pattern(pattern)?;

    dense.advance(generations);
    sparse.advance(generations);
    hashlife.advance(generations);

    Ok(AllEngineComparisonResult {
        generations,
        dense: dense.snapshot(),
        sparse: sparse.snapshot(),
        hashlife: hashlife.snapshot(),
    })
}

#[cfg(test)]
mod tests {
    use crate::generators;
    use crate::patterns;
    use crate::workloads::{all_workloads, builtin_workloads};

    use super::{compare_all_engines, compare_dense_and_sparse};

    #[test]
    fn dense_and_sparse_match_on_classic_patterns() {
        let cases = [
            (patterns::block(), 8, 4),
            (patterns::beehive(), 8, 4),
            (patterns::blinker(), 16, 8),
            (patterns::toad(), 16, 8),
            (patterns::glider(), 32, 20),
            (patterns::lightweight_spaceship(), 16, 16),
        ];

        for (pattern, generations, padding) in cases {
            let result = compare_dense_and_sparse(&pattern, generations, padding)
                .expect("dense board should fit");
            assert!(
                result.matches(),
                "dense and sparse diverged for pattern {}",
                pattern.name()
            );
        }
    }

    #[test]
    fn dense_and_sparse_match_on_builtin_workloads() {
        for workload in builtin_workloads() {
            let result = compare_dense_and_sparse(
                workload.pattern(),
                workload.generations(),
                workload.dense_padding(),
            )
            .expect("workload should fit in dense engine");

            assert!(
                result.matches(),
                "dense and sparse diverged for workload {}",
                workload.name()
            );
        }
    }

    #[test]
    fn every_engine_matches_on_classic_patterns() {
        let cases = [
            (patterns::block(), 32, 20),
            (patterns::blinker(), 32, 20),
            (patterns::glider(), 64, 40),
            (patterns::acorn(), 64, 80),
        ];

        for (pattern, generations, padding) in cases {
            let result = compare_all_engines(&pattern, generations, padding)
                .expect("all-engine comparison should run");
            assert!(result.matches(), "engines diverged for {}", pattern.name());
        }
    }

    #[test]
    fn hashlife_matches_oracles_on_every_shipped_workload() {
        for workload in all_workloads() {
            let result = compare_all_engines(
                workload.pattern(),
                workload.generations(),
                workload.dense_padding(),
            )
            .expect("shipped workload comparison should run");

            assert!(
                result.matches(),
                "engines diverged for shipped workload {}",
                workload.name()
            );
        }
    }

    #[test]
    fn dense_and_sparse_match_on_seeded_random_patterns() {
        for seed in [1_u64, 2, 3, 4] {
            let dense_pattern =
                generators::random_dense(format!("random-dense-seed-{seed}"), seed, 16, 16, 0.30)
                    .expect("pattern should generate");
            let sparse_pattern = generators::random_sparse(
                format!("random-sparse-seed-{seed}"),
                seed + 100,
                24,
                24,
                0.08,
            )
            .expect("pattern should generate");

            let dense_result =
                compare_dense_and_sparse(&dense_pattern, 12, 16).expect("comparison should run");
            let sparse_result =
                compare_dense_and_sparse(&sparse_pattern, 12, 16).expect("comparison should run");

            assert!(
                dense_result.matches(),
                "dense and sparse diverged for dense random seed {seed}"
            );
            assert!(
                sparse_result.matches(),
                "dense and sparse diverged for sparse random seed {seed}"
            );
        }
    }

    #[test]
    fn dense_and_sparse_match_on_scattered_gliders() {
        for seed in [5_u64, 17, 33] {
            let pattern = generators::scatter(
                format!("scattered-gliders-{seed}"),
                &patterns::glider(),
                12,
                48,
                48,
                seed,
            )
            .expect("pattern should generate");
            let result = compare_dense_and_sparse(&pattern, 16, 20).expect("comparison should run");

            assert!(
                result.matches(),
                "dense and sparse diverged for scattered glider seed {seed}"
            );
        }
    }

    #[test]
    fn dense_and_sparse_match_on_clustered_random_patterns() {
        let cases = [
            (21_u64, 32, 32, 3, 4, 0.35, 14, 18),
            (22_u64, 40, 24, 4, 5, 0.40, 12, 18),
            (23_u64, 48, 48, 5, 6, 0.30, 10, 20),
        ];

        for (seed, width, height, clusters, radius, probability, generations, padding) in cases {
            let pattern = generators::clustered_random(
                format!("clustered-{seed}"),
                seed,
                width,
                height,
                clusters,
                radius,
                probability,
            )
            .expect("pattern should generate");
            let result = compare_dense_and_sparse(&pattern, generations, padding)
                .expect("comparison should run");

            assert!(
                result.matches(),
                "dense and sparse diverged for clustered random seed {seed}"
            );
        }
    }
}
