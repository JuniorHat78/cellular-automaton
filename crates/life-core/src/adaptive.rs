use std::error::Error;
use std::fmt::{Display, Formatter};

use crate::{BoundingBox, Cell, Engine, HashlifeEngine, HashlifeError, SparseEngine, Universe};

pub const DEFAULT_HASHLIFE_JUMP_THRESHOLD: u64 = 64;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GenerationDelta {
    pub from_generation: u64,
    pub to_generation: u64,
    pub born: Vec<Cell>,
    pub died: Vec<Cell>,
}

impl GenerationDelta {
    pub fn estimated_bytes(&self) -> usize {
        self.born
            .len()
            .saturating_add(self.died.len())
            .saturating_mul(std::mem::size_of::<Cell>())
            .saturating_add(std::mem::size_of::<Self>())
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CellEdit {
    pub cell: Cell,
    pub alive: bool,
}

impl CellEdit {
    pub const fn set(cell: Cell, alive: bool) -> Self {
        Self { cell, alive }
    }

    pub const fn alive(cell: Cell) -> Self {
        Self::set(cell, true)
    }

    pub const fn dead(cell: Cell) -> Self {
        Self::set(cell, false)
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct EditBatch {
    edits: Vec<CellEdit>,
}

impl EditBatch {
    pub fn new(edits: impl Into<Vec<CellEdit>>) -> Self {
        Self {
            edits: edits.into(),
        }
    }

    pub fn edits(&self) -> &[CellEdit] {
        &self.edits
    }

    pub fn is_empty(&self) -> bool {
        self.edits.is_empty()
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum AdvanceOutcome {
    Stepped(Vec<GenerationDelta>),
    Jumped {
        from_generation: u64,
        to_generation: u64,
    },
}

#[derive(Debug)]
pub enum AdaptiveError {
    GenerationOverflow { generation: u64, delta: u64 },
    Hashlife(HashlifeError),
}

impl Display for AdaptiveError {
    fn fmt(&self, f: &mut Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::GenerationOverflow { generation, delta } => write!(
                f,
                "generation {generation} cannot advance by {delta} without overflowing u64"
            ),
            Self::Hashlife(error) => Display::fmt(error, f),
        }
    }
}

impl Error for AdaptiveError {
    fn source(&self) -> Option<&(dyn Error + 'static)> {
        match self {
            Self::Hashlife(error) => Some(error),
            Self::GenerationOverflow { .. } => None,
        }
    }
}

impl From<HashlifeError> for AdaptiveError {
    fn from(value: HashlifeError) -> Self {
        Self::Hashlife(value)
    }
}

#[derive(Debug, Clone)]
pub struct AdaptiveEngine {
    sparse: SparseEngine,
    hashlife_jump_threshold: u64,
}

impl AdaptiveEngine {
    pub fn new() -> Self {
        Self::from_cells_at_generation(0, [])
    }

    pub fn from_cells<I>(cells: I) -> Self
    where
        I: IntoIterator<Item = Cell>,
    {
        Self::from_cells_at_generation(0, cells)
    }

    pub fn from_cells_at_generation<I>(generation: u64, cells: I) -> Self
    where
        I: IntoIterator<Item = Cell>,
    {
        Self {
            sparse: SparseEngine::from_cells_at_generation(generation, cells),
            hashlife_jump_threshold: DEFAULT_HASHLIFE_JUMP_THRESHOLD,
        }
    }

    pub fn with_hashlife_jump_threshold(mut self, threshold: u64) -> Self {
        self.hashlife_jump_threshold = threshold.max(1);
        self
    }

    pub fn hashlife_jump_threshold(&self) -> u64 {
        self.hashlife_jump_threshold
    }

    pub fn contains(&self, cell: Cell) -> bool {
        self.sparse.contains(cell)
    }

    pub fn try_step(&mut self) -> Result<GenerationDelta, AdaptiveError> {
        if self.generation() == u64::MAX {
            return Err(AdaptiveError::GenerationOverflow {
                generation: self.generation(),
                delta: 1,
            });
        }
        Ok(self.sparse.step_with_delta())
    }

    pub fn apply_edits(&mut self, batch: &EditBatch) -> GenerationDelta {
        self.sparse.apply_edits(batch)
    }

    pub fn try_advance(&mut self, generations: u64) -> Result<AdvanceOutcome, AdaptiveError> {
        let from_generation = self.generation();
        let to_generation =
            from_generation
                .checked_add(generations)
                .ok_or(AdaptiveError::GenerationOverflow {
                    generation: from_generation,
                    delta: generations,
                })?;

        if generations == 0 {
            return Ok(AdvanceOutcome::Stepped(Vec::new()));
        }

        if generations < self.hashlife_jump_threshold {
            let mut deltas = Vec::with_capacity(generations as usize);
            for _ in 0..generations {
                deltas.push(self.sparse.step_with_delta());
            }
            return Ok(AdvanceOutcome::Stepped(deltas));
        }

        let mut hashlife = HashlifeEngine::from_cells(self.sparse.live_cells())?;
        hashlife.advance(generations);
        self.sparse = SparseEngine::from_cells_at_generation(to_generation, hashlife.live_cells());
        Ok(AdvanceOutcome::Jumped {
            from_generation,
            to_generation,
        })
    }

    pub fn replace<I>(&mut self, generation: u64, cells: I)
    where
        I: IntoIterator<Item = Cell>,
    {
        self.sparse = SparseEngine::from_cells_at_generation(generation, cells);
    }
}

impl Default for AdaptiveEngine {
    fn default() -> Self {
        Self::new()
    }
}

impl Engine for AdaptiveEngine {
    fn name(&self) -> &'static str {
        "adaptive"
    }

    fn generation(&self) -> u64 {
        self.sparse.generation()
    }

    fn population(&self) -> usize {
        self.sparse.population()
    }

    fn bounding_box(&self) -> Option<BoundingBox> {
        self.sparse.bounding_box()
    }

    fn live_cells(&self) -> Vec<Cell> {
        self.sparse.live_cells()
    }

    fn step(&mut self) {
        self.try_step()
            .expect("adaptive generation overflow while using infallible Engine::step");
    }

    fn advance(&mut self, generations: u64) {
        self.try_advance(generations)
            .expect("adaptive advance failed while using infallible Engine::advance");
    }

    fn snapshot(&self) -> Universe {
        self.sparse.snapshot()
    }
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeSet;

    use crate::{AdvanceOutcome, Cell, CellEdit, EditBatch, Engine, SparseEngine, patterns};

    use super::{AdaptiveEngine, AdaptiveError};

    #[test]
    fn ordinary_steps_report_exact_deltas() {
        let mut engine = AdaptiveEngine::from_cells(patterns::blinker().cells().iter().copied());
        let delta = engine.try_step().expect("step should succeed");

        assert_eq!(delta.from_generation, 0);
        assert_eq!(delta.to_generation, 1);
        assert_eq!(delta.born, vec![Cell::new(1, -1), Cell::new(1, 1)]);
        assert_eq!(delta.died, vec![Cell::new(0, 0), Cell::new(2, 0)]);
    }

    #[test]
    fn edits_are_atomic_and_keep_the_generation() {
        let mut engine = AdaptiveEngine::from_cells_at_generation(8_000, [Cell::new(1, 1)]);
        let delta = engine.apply_edits(&EditBatch::new(vec![
            CellEdit::alive(Cell::new(2, 2)),
            CellEdit::dead(Cell::new(1, 1)),
            CellEdit::dead(Cell::new(2, 2)),
            CellEdit::alive(Cell::new(2, 2)),
        ]));

        assert_eq!(engine.generation(), 8_000);
        assert_eq!(delta.from_generation, 8_000);
        assert_eq!(delta.to_generation, 8_000);
        assert_eq!(delta.born, vec![Cell::new(2, 2)]);
        assert_eq!(delta.died, vec![Cell::new(1, 1)]);
    }

    #[test]
    fn threshold_selects_sparse_then_hashlife_without_changing_results() {
        let cells = patterns::acorn().cells().to_vec();
        for generations in [63, 64] {
            let mut adaptive = AdaptiveEngine::from_cells(cells.clone());
            let outcome = adaptive
                .try_advance(generations)
                .expect("advance should work");
            let mut sparse = SparseEngine::from_cells(cells.clone());
            sparse.advance(generations);

            assert_eq!(
                adaptive.live_cells().into_iter().collect::<BTreeSet<_>>(),
                sparse.live_cells().into_iter().collect::<BTreeSet<_>>()
            );
            assert_eq!(adaptive.generation(), generations);
            assert_eq!(
                matches!(outcome, AdvanceOutcome::Jumped { .. }),
                generations == 64
            );
        }
    }

    #[test]
    fn overflow_is_reported_without_mutating_the_world() {
        let mut engine = AdaptiveEngine::from_cells_at_generation(u64::MAX, [Cell::new(0, 0)]);
        let error = engine.try_step().expect_err("overflow should fail");

        assert!(matches!(error, AdaptiveError::GenerationOverflow { .. }));
        assert_eq!(engine.generation(), u64::MAX);
        assert_eq!(engine.live_cells(), vec![Cell::new(0, 0)]);
    }
}
