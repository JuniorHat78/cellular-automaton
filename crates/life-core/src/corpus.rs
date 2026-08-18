use crate::rle::parse_rle;
use crate::workloads::Workload;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CorpusEntry {
    name: &'static str,
    description: &'static str,
    rle: &'static str,
    generations: u64,
    dense_padding: usize,
}

impl CorpusEntry {
    pub const fn name(self) -> &'static str {
        self.name
    }

    pub const fn description(self) -> &'static str {
        self.description
    }

    pub const fn generations(self) -> u64 {
        self.generations
    }

    pub const fn dense_padding(self) -> usize {
        self.dense_padding
    }

    pub fn workload(self) -> Workload {
        let pattern = parse_rle(self.rle, self.name)
            .expect("embedded benchmark corpus RLE must remain valid");
        Workload::new(
            self.name,
            self.description,
            pattern,
            self.generations,
            self.dense_padding,
        )
    }
}

const ENTRIES: [CorpusEntry; 4] = [
    CorpusEntry {
        name: "diehard-rle",
        description: "File-backed finite methuselah; disappears after generation 130.",
        rle: include_str!("../../../benchmarks/corpus/diehard.rle"),
        generations: 130,
        dense_padding: 132,
    },
    CorpusEntry {
        name: "gosper-glider-gun-rle",
        description: "File-backed period-30 gun for repeated structure and continuing growth.",
        rle: include_str!("../../../benchmarks/corpus/gosper-glider-gun.rle"),
        generations: 128,
        dense_padding: 96,
    },
    CorpusEntry {
        name: "pentadecathlon-rle",
        description: "File-backed period-15 oscillator for memoization-oriented comparisons.",
        rle: include_str!("../../../benchmarks/corpus/pentadecathlon.rle"),
        generations: 120,
        dense_padding: 16,
    },
    CorpusEntry {
        name: "pulsar-rle",
        description: "File-backed symmetric period-3 oscillator with repeated quadrants.",
        rle: include_str!("../../../benchmarks/corpus/pulsar.rle"),
        generations: 96,
        dense_padding: 20,
    },
];

pub fn corpus_entries() -> &'static [CorpusEntry] {
    &ENTRIES
}

pub fn corpus_workloads() -> Vec<Workload> {
    ENTRIES.iter().copied().map(CorpusEntry::workload).collect()
}

pub fn corpus_workload(name: &str) -> Option<Workload> {
    let normalized = normalize_name(name);
    ENTRIES
        .iter()
        .copied()
        .find(|entry| normalize_name(entry.name) == normalized)
        .map(CorpusEntry::workload)
}

fn normalize_name(value: &str) -> String {
    value.trim().to_ascii_lowercase().replace('_', "-")
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeSet;

    use super::{corpus_entries, corpus_workload, corpus_workloads};

    #[test]
    fn every_corpus_entry_parses_and_has_unique_names() {
        let workloads = corpus_workloads();
        let names = workloads
            .iter()
            .map(|workload| workload.name())
            .collect::<BTreeSet<_>>();

        assert_eq!(workloads.len(), corpus_entries().len());
        assert_eq!(names.len(), workloads.len());
        assert!(
            workloads
                .iter()
                .all(|workload| workload.pattern().population() > 0)
        );
    }

    #[test]
    fn corpus_lookup_accepts_normalized_names() {
        let workload = corpus_workload("PULSAR_RLE").expect("corpus workload should exist");
        assert_eq!(workload.name(), "pulsar-rle");
        assert_eq!(workload.pattern().population(), 48);
    }

    #[test]
    fn known_corpus_populations_guard_against_asset_drift() {
        let cases = [
            ("diehard-rle", 7),
            ("gosper-glider-gun-rle", 36),
            ("pentadecathlon-rle", 12),
            ("pulsar-rle", 48),
        ];

        for (name, population) in cases {
            let workload = corpus_workload(name).expect("corpus workload should exist");
            assert_eq!(workload.pattern().population(), population, "{name}");
        }
    }
}
