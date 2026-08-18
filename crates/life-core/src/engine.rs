use std::collections::{HashMap, HashSet};
use std::error::Error;
use std::fmt::{Display, Formatter};

use crate::adaptive::{CellEdit, EditBatch, GenerationDelta};
use crate::model::{BoundingBox, Cell, Pattern, Universe};
use crate::report::{EngineReport, MemoryUsage};

pub trait Engine {
    fn name(&self) -> &'static str;
    fn generation(&self) -> u64;
    fn population(&self) -> usize;
    fn bounding_box(&self) -> Option<BoundingBox>;
    fn live_cells(&self) -> Vec<Cell>;
    fn step(&mut self);
    fn memory_usage(&self) -> MemoryUsage {
        MemoryUsage::unavailable()
    }
    fn metrics(&self) -> Vec<(String, String)> {
        Vec::new()
    }

    fn report(&self) -> EngineReport {
        EngineReport::new(
            self.name(),
            self.generation(),
            self.population(),
            self.bounding_box(),
            self.memory_usage(),
            self.metrics(),
        )
    }

    fn advance(&mut self, generations: u64) {
        for _ in 0..generations {
            self.step();
        }
    }

    fn snapshot(&self) -> Universe {
        Universe::from_cells(self.generation(), self.live_cells())
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum DenseEngineError {
    ZeroSizedBoard { width: usize, height: usize },
    BoardTooLarge { width: usize, height: usize },
    PaddingTooLarge(usize),
    PatternOutOfBounds { cell: Cell, board: BoundingBox },
}

impl Display for DenseEngineError {
    fn fmt(&self, f: &mut Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::ZeroSizedBoard { width, height } => {
                write!(
                    f,
                    "dense board dimensions must be non-zero, got {width}x{height}"
                )
            }
            Self::BoardTooLarge { width, height } => {
                write!(
                    f,
                    "dense board is too large to allocate safely: {width}x{height}"
                )
            }
            Self::PaddingTooLarge(padding) => {
                write!(
                    f,
                    "padding value {padding} does not fit into i64 coordinates"
                )
            }
            Self::PatternOutOfBounds { cell, board } => write!(
                f,
                "cell ({}, {}) is outside the dense board x={}..{}, y={}..{}",
                cell.x, cell.y, board.min_x, board.max_x, board.min_y, board.max_y
            ),
        }
    }
}

impl Error for DenseEngineError {}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DenseEngine {
    width: usize,
    height: usize,
    min_x: i64,
    min_y: i64,
    generation: u64,
    current: Vec<bool>,
    next: Vec<bool>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SparseEngine {
    generation: u64,
    live_cells: HashSet<Cell>,
    stats: SparseEngineStats,
    peak_heap_bytes: usize,
}

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct SparseEngineStats {
    pub generation: u64,
    pub population: usize,
    pub last_candidate_cells: usize,
    pub last_births: usize,
    pub last_survivals: usize,
    pub last_deaths: usize,
    pub max_population: usize,
    pub max_candidate_cells: usize,
}

impl DenseEngine {
    pub fn with_bounds(
        width: usize,
        height: usize,
        min_x: i64,
        min_y: i64,
    ) -> Result<Self, DenseEngineError> {
        if width == 0 || height == 0 {
            return Err(DenseEngineError::ZeroSizedBoard { width, height });
        }

        let len = width
            .checked_mul(height)
            .ok_or(DenseEngineError::BoardTooLarge { width, height })?;
        let width_i64 =
            i64::try_from(width).map_err(|_| DenseEngineError::BoardTooLarge { width, height })?;
        let height_i64 =
            i64::try_from(height).map_err(|_| DenseEngineError::BoardTooLarge { width, height })?;
        if min_x.checked_add(width_i64 - 1).is_none() || min_y.checked_add(height_i64 - 1).is_none()
        {
            return Err(DenseEngineError::BoardTooLarge { width, height });
        }

        let mut current = Vec::new();
        current
            .try_reserve_exact(len)
            .map_err(|_| DenseEngineError::BoardTooLarge { width, height })?;
        current.resize(len, false);
        let mut next = Vec::new();
        next.try_reserve_exact(len)
            .map_err(|_| DenseEngineError::BoardTooLarge { width, height })?;
        next.resize(len, false);

        Ok(Self {
            width,
            height,
            min_x,
            min_y,
            generation: 0,
            current,
            next,
        })
    }

    pub fn from_pattern(pattern: &Pattern, padding: usize) -> Result<Self, DenseEngineError> {
        let padding =
            i64::try_from(padding).map_err(|_| DenseEngineError::PaddingTooLarge(padding))?;

        let board = pattern
            .bounding_box()
            .unwrap_or(BoundingBox::new(0, 0, 0, 0))
            .expand(padding);

        let mut engine =
            Self::with_bounds(board.width(), board.height(), board.min_x, board.min_y)?;
        engine.seed(pattern.cells())?;
        Ok(engine)
    }

    pub fn board_width(&self) -> usize {
        self.width
    }

    pub fn board_height(&self) -> usize {
        self.height
    }

    pub fn board_bounds(&self) -> BoundingBox {
        BoundingBox::new(
            self.min_x,
            self.min_x + i64::try_from(self.width).expect("validated dense width") - 1,
            self.min_y,
            self.min_y + i64::try_from(self.height).expect("validated dense height") - 1,
        )
    }

    pub fn seed(&mut self, cells: &[Cell]) -> Result<(), DenseEngineError> {
        let board = self.board_bounds();

        for &cell in cells {
            let Some(index) = self.index_of(cell) else {
                return Err(DenseEngineError::PatternOutOfBounds { cell, board });
            };

            self.current[index] = true;
        }

        Ok(())
    }

    fn index_of(&self, cell: Cell) -> Option<usize> {
        let rel_x = i128::from(cell.x) - i128::from(self.min_x);
        let rel_y = i128::from(cell.y) - i128::from(self.min_y);

        if rel_x < 0 || rel_y < 0 {
            return None;
        }

        let rel_x = usize::try_from(rel_x).ok()?;
        let rel_y = usize::try_from(rel_y).ok()?;

        if rel_x >= self.width || rel_y >= self.height {
            return None;
        }

        Some(rel_y * self.width + rel_x)
    }

    fn cell_for_index(&self, x: usize, y: usize) -> Cell {
        Cell::new(
            self.min_x + i64::try_from(x).expect("validated dense x index"),
            self.min_y + i64::try_from(y).expect("validated dense y index"),
        )
    }

    fn neighbor_count_at(&self, x: usize, y: usize) -> u8 {
        let mut count = 0;

        for dy in -1isize..=1 {
            for dx in -1isize..=1 {
                if dx == 0 && dy == 0 {
                    continue;
                }

                let nx = x as isize + dx;
                let ny = y as isize + dy;

                if nx < 0 || ny < 0 {
                    continue;
                }

                let nx = nx as usize;
                let ny = ny as usize;

                if nx >= self.width || ny >= self.height {
                    continue;
                }

                if self.current[ny * self.width + nx] {
                    count += 1;
                }
            }
        }

        count
    }
}

impl Engine for DenseEngine {
    fn name(&self) -> &'static str {
        "dense"
    }

    fn generation(&self) -> u64 {
        self.generation
    }

    fn population(&self) -> usize {
        self.current.iter().filter(|&&alive| alive).count()
    }

    fn bounding_box(&self) -> Option<BoundingBox> {
        BoundingBox::from_cells_iter(self.live_cells())
    }

    fn live_cells(&self) -> Vec<Cell> {
        let mut cells = Vec::new();

        for y in 0..self.height {
            for x in 0..self.width {
                if self.current[y * self.width + x] {
                    cells.push(self.cell_for_index(x, y));
                }
            }
        }

        cells
    }

    fn step(&mut self) {
        for y in 0..self.height {
            for x in 0..self.width {
                let index = y * self.width + x;
                let neighbors = self.neighbor_count_at(x, y);
                let alive = self.current[index];

                self.next[index] = matches!((alive, neighbors), (true, 2 | 3) | (false, 3));
            }
        }

        std::mem::swap(&mut self.current, &mut self.next);
        self.generation += 1;
    }

    fn memory_usage(&self) -> MemoryUsage {
        let bytes = vec_bool_heap_bytes(&self.current) + vec_bool_heap_bytes(&self.next);
        MemoryUsage::new(bytes, bytes, "vec-bool-capacity")
    }

    fn metrics(&self) -> Vec<(String, String)> {
        vec![
            ("board_width".to_string(), self.width.to_string()),
            ("board_height".to_string(), self.height.to_string()),
        ]
    }
}

impl SparseEngine {
    pub fn new() -> Self {
        Self {
            generation: 0,
            live_cells: HashSet::new(),
            stats: SparseEngineStats::default(),
            peak_heap_bytes: 0,
        }
    }

    pub fn from_pattern(pattern: &Pattern) -> Self {
        Self::from_cells(pattern.cells().iter().copied())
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
        let live_cells = cells.into_iter().collect::<HashSet<_>>();
        let population = live_cells.len();
        let heap_bytes = hash_set_heap_bytes(live_cells.capacity());
        Self {
            generation,
            live_cells,
            stats: SparseEngineStats {
                generation,
                population,
                max_population: population,
                ..SparseEngineStats::default()
            },
            peak_heap_bytes: heap_bytes,
        }
    }

    pub fn seed(&mut self, cells: &[Cell]) {
        self.live_cells.extend(cells.iter().copied());
        self.stats.population = self.live_cells.len();
        self.stats.max_population = self.stats.max_population.max(self.stats.population);
        self.peak_heap_bytes = self
            .peak_heap_bytes
            .max(hash_set_heap_bytes(self.live_cells.capacity()));
    }

    pub fn stats(&self) -> &SparseEngineStats {
        &self.stats
    }

    pub fn contains(&self, cell: Cell) -> bool {
        self.live_cells.contains(&cell)
    }

    pub fn step_with_delta(&mut self) -> GenerationDelta {
        let from_generation = self.generation;
        let previous = self.live_cells.clone();
        self.step_internal();

        let mut born = self
            .live_cells
            .difference(&previous)
            .copied()
            .collect::<Vec<_>>();
        let mut died = previous
            .difference(&self.live_cells)
            .copied()
            .collect::<Vec<_>>();
        born.sort_unstable();
        died.sort_unstable();

        GenerationDelta {
            from_generation,
            to_generation: self.generation,
            born,
            died,
        }
    }

    pub fn apply_edits(&mut self, batch: &EditBatch) -> GenerationDelta {
        let mut final_edits = std::collections::BTreeMap::new();
        for &CellEdit { cell, alive } in batch.edits() {
            final_edits.insert(cell, alive);
        }

        let mut born = Vec::new();
        let mut died = Vec::new();
        for (cell, alive) in final_edits {
            match (self.live_cells.contains(&cell), alive) {
                (false, true) => {
                    self.live_cells.insert(cell);
                    born.push(cell);
                }
                (true, false) => {
                    self.live_cells.remove(&cell);
                    died.push(cell);
                }
                _ => {}
            }
        }

        self.stats.population = self.live_cells.len();
        self.stats.max_population = self.stats.max_population.max(self.live_cells.len());
        self.peak_heap_bytes = self
            .peak_heap_bytes
            .max(hash_set_heap_bytes(self.live_cells.capacity()));

        GenerationDelta {
            from_generation: self.generation,
            to_generation: self.generation,
            born,
            died,
        }
    }

    fn step_internal(&mut self) {
        let mut neighbor_counts = HashMap::<Cell, u8>::new();
        let previous_population = self.live_cells.len();

        for &cell in &self.live_cells {
            for neighbor in cell.neighbors() {
                *neighbor_counts.entry(neighbor).or_insert(0) += 1;
            }
        }

        let candidate_cells = neighbor_counts.len();
        let candidate_capacity = neighbor_counts.capacity();
        let mut births = 0usize;
        let mut survivals = 0usize;
        let mut next_live_cells = HashSet::new();

        for (cell, count) in neighbor_counts {
            let survives = count == 3 || (count == 2 && self.live_cells.contains(&cell));
            if survives {
                if self.live_cells.contains(&cell) {
                    survivals += 1;
                } else {
                    births += 1;
                }
                next_live_cells.insert(cell);
            }
        }

        let working_heap_bytes = hash_set_heap_bytes(self.live_cells.capacity())
            .saturating_add(hash_map_heap_bytes(candidate_capacity))
            .saturating_add(hash_set_heap_bytes(next_live_cells.capacity()));
        self.peak_heap_bytes = self.peak_heap_bytes.max(working_heap_bytes);

        let deaths = previous_population.saturating_sub(survivals);
        self.live_cells = next_live_cells;
        self.generation += 1;
        self.stats = SparseEngineStats {
            generation: self.generation,
            population: self.live_cells.len(),
            last_candidate_cells: candidate_cells,
            last_births: births,
            last_survivals: survivals,
            last_deaths: deaths,
            max_population: self.stats.max_population.max(self.live_cells.len()),
            max_candidate_cells: self.stats.max_candidate_cells.max(candidate_cells),
        };
    }
}

impl Default for SparseEngine {
    fn default() -> Self {
        Self::new()
    }
}

impl Engine for SparseEngine {
    fn name(&self) -> &'static str {
        "sparse"
    }

    fn generation(&self) -> u64 {
        self.generation
    }

    fn population(&self) -> usize {
        self.live_cells.len()
    }

    fn bounding_box(&self) -> Option<BoundingBox> {
        BoundingBox::from_cells_iter(self.live_cells.iter().copied())
    }

    fn live_cells(&self) -> Vec<Cell> {
        let mut cells = self.live_cells.iter().copied().collect::<Vec<_>>();
        cells.sort_unstable();
        cells
    }

    fn step(&mut self) {
        self.step_internal();
    }

    fn metrics(&self) -> Vec<(String, String)> {
        vec![
            ("population".to_string(), self.stats.population.to_string()),
            (
                "last_candidate_cells".to_string(),
                self.stats.last_candidate_cells.to_string(),
            ),
            (
                "last_births".to_string(),
                self.stats.last_births.to_string(),
            ),
            (
                "last_survivals".to_string(),
                self.stats.last_survivals.to_string(),
            ),
            (
                "last_deaths".to_string(),
                self.stats.last_deaths.to_string(),
            ),
            (
                "max_candidate_cells".to_string(),
                self.stats.max_candidate_cells.to_string(),
            ),
            (
                "max_population".to_string(),
                self.stats.max_population.to_string(),
            ),
            (
                "live_cell_capacity".to_string(),
                self.live_cells.capacity().to_string(),
            ),
        ]
    }

    fn memory_usage(&self) -> MemoryUsage {
        let current = hash_set_heap_bytes(self.live_cells.capacity());
        MemoryUsage::new(
            current,
            self.peak_heap_bytes.max(current),
            "hash-table-capacity-estimate",
        )
    }
}

fn vec_bool_heap_bytes(values: &Vec<bool>) -> usize {
    values.capacity().div_ceil(8)
}

fn hash_set_heap_bytes(capacity: usize) -> usize {
    capacity.saturating_mul(std::mem::size_of::<Cell>() + 1)
}

fn hash_map_heap_bytes(capacity: usize) -> usize {
    capacity.saturating_mul(std::mem::size_of::<(Cell, u8)>() + 1)
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeSet;

    use crate::patterns;

    use super::{DenseEngine, Engine, SparseEngine};

    fn assert_same_cells(left: &[crate::Cell], right: &[crate::Cell]) {
        let left = left.iter().copied().collect::<BTreeSet<_>>();
        let right = right.iter().copied().collect::<BTreeSet<_>>();
        assert_eq!(left, right);
    }

    #[test]
    fn block_remains_stable() {
        let pattern = patterns::block();
        let mut engine = DenseEngine::from_pattern(&pattern, 2).expect("pattern should fit");

        let start = engine.live_cells();
        engine.advance(4);

        assert_same_cells(&start, &engine.live_cells());
        assert_eq!(engine.population(), 4);
    }

    #[test]
    fn blinker_returns_after_two_steps() {
        let pattern = patterns::blinker();
        let mut engine = DenseEngine::from_pattern(&pattern, 3).expect("pattern should fit");

        let start = engine.live_cells();
        engine.advance(2);

        assert_same_cells(&start, &engine.live_cells());
        assert_eq!(engine.generation(), 2);
    }

    #[test]
    fn glider_moves_diagonally_after_four_steps() {
        let pattern = patterns::glider();
        let expected = pattern.translated(1, 1);
        let mut engine = DenseEngine::from_pattern(&pattern, 6).expect("pattern should fit");

        engine.advance(4);

        assert_same_cells(expected.cells(), &engine.live_cells());
        assert_eq!(engine.generation(), 4);
    }

    #[test]
    fn sparse_block_remains_stable() {
        let pattern = patterns::block();
        let mut engine = SparseEngine::from_pattern(&pattern);

        let start = engine.live_cells();
        engine.advance(4);

        assert_same_cells(&start, &engine.live_cells());
        assert_eq!(engine.population(), 4);
    }

    #[test]
    fn sparse_glider_moves_diagonally_after_four_steps() {
        let pattern = patterns::glider();
        let expected = pattern.translated(1, 1);
        let mut engine = SparseEngine::from_pattern(&pattern);

        engine.advance(4);

        assert_same_cells(expected.cells(), &engine.live_cells());
        assert_eq!(engine.generation(), 4);
    }

    #[test]
    fn sparse_engine_tracks_candidate_statistics() {
        let pattern = patterns::blinker();
        let mut engine = SparseEngine::from_pattern(&pattern);

        engine.step();

        let stats = engine.stats();
        assert_eq!(stats.generation, 1);
        assert!(stats.last_candidate_cells >= 9);
        assert!(stats.max_candidate_cells >= stats.last_candidate_cells);
        assert_eq!(stats.population, engine.population());
    }

    #[test]
    fn engine_report_contains_sparse_metrics() {
        let pattern = patterns::glider();
        let mut engine = SparseEngine::from_pattern(&pattern);
        engine.advance(4);

        let report = engine.report();
        assert_eq!(report.engine(), "sparse");
        assert!(
            report
                .metrics()
                .iter()
                .any(|(key, _)| key == "last_candidate_cells")
        );
        assert!(report.memory().current_heap_bytes() > 0);
        assert!(report.memory().peak_heap_bytes() >= report.memory().current_heap_bytes());
        assert_eq!(report.memory().method(), "hash-table-capacity-estimate");
    }

    #[test]
    fn dense_memory_tracks_both_bit_packed_boards() {
        let engine =
            DenseEngine::from_pattern(&patterns::glider(), 6).expect("dense pattern should fit");
        let memory = engine.memory_usage();

        assert!(memory.current_heap_bytes() > 0);
        assert_eq!(memory.current_heap_bytes(), memory.peak_heap_bytes());
        assert_eq!(memory.method(), "vec-bool-capacity");
    }
}
