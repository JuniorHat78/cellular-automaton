use crate::generators;
use crate::model::Pattern;
use crate::patterns;

pub const DEFAULT_IMPORTED_WORKLOAD_GENERATIONS: u64 = 64;
pub const DEFAULT_IMPORTED_WORKLOAD_DENSE_PADDING: usize = 32;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WorkloadCategory {
    Standard,
    HugeJump,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Workload {
    name: String,
    description: String,
    pattern: Pattern,
    generations: u64,
    dense_padding: usize,
    category: WorkloadCategory,
}

impl Workload {
    pub fn new(
        name: impl Into<String>,
        description: impl Into<String>,
        pattern: Pattern,
        generations: u64,
        dense_padding: usize,
    ) -> Self {
        Self {
            name: name.into(),
            description: description.into(),
            pattern,
            generations,
            dense_padding,
            category: WorkloadCategory::Standard,
        }
    }

    pub fn from_pattern(
        pattern: Pattern,
        generations: u64,
        dense_padding: usize,
        description: impl Into<String>,
    ) -> Self {
        let name = pattern.name().to_string();
        Self::new(name, description, pattern, generations, dense_padding)
    }

    pub fn with_overrides(
        mut self,
        generations: Option<u64>,
        dense_padding: Option<usize>,
    ) -> Self {
        if let Some(generations) = generations {
            self.generations = generations;
        }

        if let Some(dense_padding) = dense_padding {
            self.dense_padding = dense_padding;
        }

        self
    }

    pub fn with_category(mut self, category: WorkloadCategory) -> Self {
        self.category = category;
        self
    }

    pub fn name(&self) -> &str {
        &self.name
    }

    pub fn description(&self) -> &str {
        &self.description
    }

    pub fn pattern(&self) -> &Pattern {
        &self.pattern
    }

    pub fn generations(&self) -> u64 {
        self.generations
    }

    pub fn dense_padding(&self) -> usize {
        self.dense_padding
    }

    pub fn category(&self) -> WorkloadCategory {
        self.category
    }
}

pub fn builtin_workloads() -> Vec<Workload> {
    vec![
        Workload::new(
            "glider-short",
            "Single glider evolved long enough to expose diagonal drift.",
            patterns::glider(),
            128,
            48,
        ),
        Workload::new(
            "acorn-medium",
            "Methuselah seed that stays tractable for both dense and sparse engines.",
            patterns::acorn(),
            64,
            80,
        ),
        Workload::new(
            "tiled-blinkers-small",
            "A small repeated oscillator field for baseline dense vs sparse comparisons.",
            generators::tile("tiled-blinkers-small", &patterns::blinker(), 8, 8, 4, 4),
            32,
            8,
        ),
        Workload::new(
            "random-dense-32-seed1",
            "Deterministic dense random board used for differential testing and baseline timing.",
            generators::random_dense("random-dense-32-seed1", 1, 32, 32, 0.35)
                .expect("built-in workload should generate"),
            24,
            28,
        ),
        Workload::new(
            "random-sparse-48-seed7",
            "Deterministic sparse random board on a larger footprint.",
            generators::random_sparse("random-sparse-48-seed7", 7, 48, 48, 0.08)
                .expect("built-in workload should generate"),
            24,
            28,
        ),
        Workload::new(
            "scattered-gliders-seed3",
            "Repeated gliders placed across a wider field.",
            generators::scatter(
                "scattered-gliders-seed3",
                &patterns::glider(),
                20,
                96,
                96,
                3,
            )
            .expect("built-in workload should generate"),
            32,
            40,
        ),
        Workload::new(
            "clustered-random-64-seed9",
            "Deterministic clustered random board for more realistic non-uniform density.",
            generators::clustered_random("clustered-random-64-seed9", 9, 64, 64, 5, 7, 0.42)
                .expect("built-in workload should generate"),
            20,
            32,
        ),
        Workload::new(
            "tiled-lwss-small",
            "A repeated lightweight spaceship pattern that starts to stress movement and spacing.",
            generators::tile(
                "tiled-lwss-small",
                &patterns::lightweight_spaceship(),
                4,
                3,
                10,
                8,
            ),
            20,
            28,
        ),
    ]
}

pub fn builtin_workload(name: &str) -> Option<Workload> {
    let normalized = normalize_name(name);
    builtin_workloads()
        .into_iter()
        .find(|workload| normalize_name(workload.name()) == normalized)
}

/// Returns every workload shipped with the library, including generated
/// workloads and RLE assets embedded from the benchmark corpus.
pub fn all_workloads() -> Vec<Workload> {
    let mut workloads = builtin_workloads();
    workloads.extend(crate::corpus::corpus_workloads());
    workloads
}

/// Structured workloads intended only for Hashlife-scale generation jumps.
/// They are excluded from [`all_workloads`] so routine three-engine runs remain
/// bounded and reproducible.
pub fn huge_jump_workloads() -> Vec<Workload> {
    let pulsar = crate::corpus::corpus_workload("pulsar-rle")
        .expect("embedded pulsar workload must exist")
        .pattern()
        .clone();
    let gun = crate::corpus::corpus_workload("gosper-glider-gun-rle")
        .expect("embedded gun workload must exist")
        .pattern()
        .clone();
    vec![
        Workload::new(
            "glider-jump-2p10",
            "Glider evolved 2^10 generations; exact displacement remains easy to verify.",
            patterns::glider(),
            1_u64 << 10,
            300,
        ),
        Workload::new(
            "glider-jump-2p20",
            "Glider evolved 2^20 generations to exercise large spatial coordinates.",
            patterns::glider(),
            1_u64 << 20,
            300,
        ),
        Workload::new(
            "glider-jump-2p32",
            "Glider evolved 2^32 generations, beyond any practical step-by-step run.",
            patterns::glider(),
            1_u64 << 32,
            300,
        ),
        Workload::new(
            "glider-jump-2p40",
            "Glider evolved 2^40 generations to validate i64 output coordinates.",
            patterns::glider(),
            1_u64 << 40,
            300,
        ),
        Workload::new(
            "block-jump-2p50",
            "Stable block evolved 2^50 generations as a cache-scaling baseline.",
            patterns::block(),
            1_u64 << 50,
            8,
        ),
        Workload::new(
            "pulsar-cycles-3x2p18",
            "Period-3 pulsar evolved through 2^18 complete cycles.",
            pulsar,
            3 * (1_u64 << 18),
            32,
        ),
        Workload::new(
            "gosper-gun-jump-2p16",
            "Gosper gun evolved 2^16 generations with continuing glider output.",
            gun,
            1_u64 << 16,
            300,
        ),
    ]
    .into_iter()
    .map(|workload| workload.with_category(WorkloadCategory::HugeJump))
    .collect()
}

/// Every discoverable named workload, including the protected huge-jump suite.
pub fn named_workloads() -> Vec<Workload> {
    let mut workloads = all_workloads();
    workloads.extend(huge_jump_workloads());
    workloads
}

/// Looks up any shipped workload by its normalized name.
pub fn workload(name: &str) -> Option<Workload> {
    let normalized = normalize_name(name);
    builtin_workload(name)
        .or_else(|| crate::corpus::corpus_workload(name))
        .or_else(|| {
            huge_jump_workloads()
                .into_iter()
                .find(|workload| normalize_name(workload.name()) == normalized)
        })
}

fn normalize_name(value: &str) -> String {
    value.trim().to_ascii_lowercase().replace('_', "-")
}

#[cfg(test)]
mod tests {
    use super::{
        Workload, WorkloadCategory, all_workloads, builtin_workload, builtin_workloads,
        huge_jump_workloads, named_workloads, workload,
    };
    use crate::patterns;

    #[test]
    fn builtin_workloads_are_named_uniquely() {
        let workloads = builtin_workloads();
        let mut names = workloads
            .iter()
            .map(|workload| workload.name())
            .collect::<Vec<_>>();
        names.sort_unstable();
        names.dedup();

        assert_eq!(names.len(), workloads.len());
    }

    #[test]
    fn builtin_workload_lookup_accepts_underscores() {
        let workload = builtin_workload("glider_short").expect("workload should exist");
        assert_eq!(workload.name(), "glider-short");
    }

    #[test]
    fn workload_can_be_built_from_an_arbitrary_pattern() {
        let workload = Workload::from_pattern(
            patterns::glider().translated(10, 10),
            96,
            40,
            "Imported from RLE",
        );

        assert_eq!(workload.name(), "glider");
        assert_eq!(workload.description(), "Imported from RLE");
        assert_eq!(workload.generations(), 96);
        assert_eq!(workload.dense_padding(), 40);
        assert_eq!(workload.pattern().population(), 5);
    }

    #[test]
    fn workload_overrides_only_change_requested_fields() {
        let workload = Workload::from_pattern(patterns::glider(), 96, 40, "Imported from RLE")
            .with_overrides(Some(12), None);

        assert_eq!(workload.name(), "glider");
        assert_eq!(workload.description(), "Imported from RLE");
        assert_eq!(workload.generations(), 12);
        assert_eq!(workload.dense_padding(), 40);
    }

    #[test]
    fn all_workloads_include_generated_and_rle_sources() {
        let workloads = all_workloads();

        assert!(workloads.iter().any(|item| item.name() == "glider-short"));
        assert!(workloads.iter().any(|item| item.name() == "pulsar-rle"));
        assert_eq!(
            workload("gosper_glider_gun_rle")
                .expect("corpus workload should resolve")
                .name(),
            "gosper-glider-gun-rle"
        );
    }

    #[test]
    fn huge_jump_workloads_are_discoverable_but_not_in_routine_all_runs() {
        let routine = all_workloads();
        let huge = huge_jump_workloads();
        let named = named_workloads();

        assert!(
            routine
                .iter()
                .all(|item| item.category() == WorkloadCategory::Standard)
        );
        assert!(
            huge.iter()
                .all(|item| item.category() == WorkloadCategory::HugeJump)
        );
        assert!(named.len() > routine.len());
        assert!(workload("glider_jump_2p40").is_some());
        assert_eq!(huge.len(), 7);
        assert!(huge.iter().all(|item| item.generations() >= (1_u64 << 10)));
        assert_eq!(
            workload("block-jump-2p50")
                .expect("stable huge workload should exist")
                .generations(),
            1_u64 << 50
        );
    }
}
