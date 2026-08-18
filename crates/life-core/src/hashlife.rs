use std::collections::HashMap;
use std::error::Error;
use std::fmt::{Display, Formatter};

use crate::engine::{Engine, SparseEngine};
use crate::model::{BoundingBox, Cell, Pattern};
use crate::report::MemoryUsage;

const MIN_ROOT_LEVEL: u32 = 2;
const MAX_ROOT_LEVEL: u32 = 64;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct HashlifeNodeId(usize);

impl HashlifeNodeId {
    pub const fn index(self) -> usize {
        self.0
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum HashlifeError {
    LevelTooLarge(u32),
    MismatchedChildLevels([u32; 4]),
    FutureRequiresLevel(u32),
    JumpExponentTooLarge { exponent: u32, level: u32 },
}

impl Display for HashlifeError {
    fn fmt(&self, f: &mut Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::LevelTooLarge(level) => write!(
                f,
                "Hashlife node level {level} exceeds the supported maximum of {MAX_ROOT_LEVEL}"
            ),
            Self::MismatchedChildLevels(levels) => write!(
                f,
                "Hashlife child levels must match, got [{}, {}, {}, {}]",
                levels[0], levels[1], levels[2], levels[3]
            ),
            Self::FutureRequiresLevel(level) => write!(
                f,
                "Hashlife future computation requires level 2 or greater, got level {level}"
            ),
            Self::JumpExponentTooLarge { exponent, level } => write!(
                f,
                "a level-{level} Hashlife node can jump by at most 2^{}, not 2^{exponent}",
                level.saturating_sub(2)
            ),
        }
    }
}

impl Error for HashlifeError {}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
enum NodeKey {
    Leaf(bool),
    Branch([HashlifeNodeId; 4]),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Node {
    level: u32,
    population: usize,
    children: Option<[HashlifeNodeId; 4]>,
}

/// Canonical storage for Hashlife nodes and their memoized maximum-step futures.
///
/// A node at level `n` represents a `2^n` square. Calling [`Self::future`] on a
/// node of level `n >= 2` returns its centered level-`n - 1` region after
/// `2^(n - 2)` generations.
#[derive(Debug, Clone)]
pub struct HashlifeInterner {
    nodes: Vec<Node>,
    nodes_by_key: HashMap<NodeKey, HashlifeNodeId>,
    empty_nodes: Vec<HashlifeNodeId>,
    future_cache: HashMap<(HashlifeNodeId, u32), HashlifeNodeId>,
    intern_hits: u64,
    intern_misses: u64,
    future_hits: u64,
    future_misses: u64,
}

impl HashlifeInterner {
    pub fn new() -> Self {
        let dead = HashlifeNodeId(0);
        let live = HashlifeNodeId(1);
        let nodes = vec![
            Node {
                level: 0,
                population: 0,
                children: None,
            },
            Node {
                level: 0,
                population: 1,
                children: None,
            },
        ];
        let nodes_by_key =
            HashMap::from([(NodeKey::Leaf(false), dead), (NodeKey::Leaf(true), live)]);

        Self {
            nodes,
            nodes_by_key,
            empty_nodes: vec![dead],
            future_cache: HashMap::new(),
            intern_hits: 0,
            intern_misses: 2,
            future_hits: 0,
            future_misses: 0,
        }
    }

    pub const fn dead_cell(&self) -> HashlifeNodeId {
        HashlifeNodeId(0)
    }

    pub const fn live_cell(&self) -> HashlifeNodeId {
        HashlifeNodeId(1)
    }

    pub fn level(&self, node: HashlifeNodeId) -> u32 {
        self.node(node).level
    }

    pub fn population(&self, node: HashlifeNodeId) -> usize {
        self.node(node).population
    }

    pub fn unique_node_count(&self) -> usize {
        self.nodes.len()
    }

    pub fn future_cache_entries(&self) -> usize {
        self.future_cache.len()
    }

    pub fn intern_hits(&self) -> u64 {
        self.intern_hits
    }

    pub fn intern_misses(&self) -> u64 {
        self.intern_misses
    }

    pub fn future_hits(&self) -> u64 {
        self.future_hits
    }

    pub fn future_misses(&self) -> u64 {
        self.future_misses
    }

    pub fn empty(&mut self, level: u32) -> Result<HashlifeNodeId, HashlifeError> {
        if level > MAX_ROOT_LEVEL {
            return Err(HashlifeError::LevelTooLarge(level));
        }

        while self.empty_nodes.len() <= level as usize {
            let child = *self
                .empty_nodes
                .last()
                .expect("the dead level-zero node always exists");
            let parent = self.join_unchecked([child; 4]);
            self.empty_nodes.push(parent);
        }

        Ok(self.empty_nodes[level as usize])
    }

    pub fn join(&mut self, children: [HashlifeNodeId; 4]) -> Result<HashlifeNodeId, HashlifeError> {
        let levels = children.map(|child| self.level(child));
        if !levels.iter().all(|level| *level == levels[0]) {
            return Err(HashlifeError::MismatchedChildLevels(levels));
        }
        if levels[0] >= MAX_ROOT_LEVEL {
            return Err(HashlifeError::LevelTooLarge(levels[0] + 1));
        }

        Ok(self.join_unchecked(children))
    }

    pub fn future(&mut self, node: HashlifeNodeId) -> Result<HashlifeNodeId, HashlifeError> {
        let level = self.level(node);
        if level < 2 {
            return Err(HashlifeError::FutureRequiresLevel(level));
        }
        Ok(self.future_unchecked(node))
    }

    /// Returns the centered half of `node` after `2^jump_exponent`
    /// generations. Smaller-than-natural jumps are memoized separately.
    pub fn future_pow2(
        &mut self,
        node: HashlifeNodeId,
        jump_exponent: u32,
    ) -> Result<HashlifeNodeId, HashlifeError> {
        let level = self.level(node);
        if level < 2 {
            return Err(HashlifeError::FutureRequiresLevel(level));
        }
        if jump_exponent > level - 2 {
            return Err(HashlifeError::JumpExponentTooLarge {
                exponent: jump_exponent,
                level,
            });
        }
        Ok(self.future_pow2_unchecked(node, jump_exponent))
    }

    fn node(&self, node: HashlifeNodeId) -> Node {
        self.nodes[node.0]
    }

    fn children(&self, node: HashlifeNodeId) -> [HashlifeNodeId; 4] {
        self.node(node)
            .children
            .expect("non-leaf Hashlife nodes always have four children")
    }

    fn join_unchecked(&mut self, children: [HashlifeNodeId; 4]) -> HashlifeNodeId {
        let key = NodeKey::Branch(children);
        if let Some(&node) = self.nodes_by_key.get(&key) {
            self.intern_hits += 1;
            return node;
        }

        let child_level = self.level(children[0]);
        let population = children.iter().fold(0usize, |total, child| {
            total.saturating_add(self.population(*child))
        });
        let node = HashlifeNodeId(self.nodes.len());
        self.nodes.push(Node {
            level: child_level + 1,
            population,
            children: Some(children),
        });
        self.nodes_by_key.insert(key, node);
        self.intern_misses += 1;
        node
    }

    fn future_unchecked(&mut self, node: HashlifeNodeId) -> HashlifeNodeId {
        let jump_exponent = self.level(node) - 2;
        self.future_pow2_unchecked(node, jump_exponent)
    }

    fn future_pow2_unchecked(
        &mut self,
        node: HashlifeNodeId,
        jump_exponent: u32,
    ) -> HashlifeNodeId {
        let key = (node, jump_exponent);
        if let Some(&future) = self.future_cache.get(&key) {
            self.future_hits += 1;
            return future;
        }

        self.future_misses += 1;
        let level = self.level(node);
        let result = if self.population(node) == 0 {
            self.empty(level - 1)
                .expect("a smaller empty node must be supported")
        } else if level == 2 {
            self.base_future(node)
        } else if jump_exponent < level - 2 {
            self.partial_future(node, jump_exponent)
        } else {
            self.recursive_future(node)
        };
        self.future_cache.insert(key, result);
        result
    }

    fn base_future(&mut self, node: HashlifeNodeId) -> HashlifeNodeId {
        let mut output = [self.dead_cell(); 4];
        for (index, (x, y)) in [(1_u32, 1_u32), (2, 1), (1, 2), (2, 2)]
            .into_iter()
            .enumerate()
        {
            let mut neighbors = 0;
            for dy in -1_i32..=1 {
                for dx in -1_i32..=1 {
                    if dx == 0 && dy == 0 {
                        continue;
                    }
                    if self.is_alive_at(
                        node,
                        (i64::from(x) + i64::from(dx)) as u32,
                        (i64::from(y) + i64::from(dy)) as u32,
                    ) {
                        neighbors += 1;
                    }
                }
            }

            let alive = self.is_alive_at(node, x, y);
            if matches!((alive, neighbors), (true, 2 | 3) | (false, 3)) {
                output[index] = self.live_cell();
            }
        }

        self.join_unchecked(output)
    }

    fn recursive_future(&mut self, node: HashlifeNodeId) -> HashlifeNodeId {
        let overlapping = self.overlapping_nine(node);
        let evolved = overlapping.map(|part| self.future_unchecked(part));

        let north_west = self.join_unchecked([evolved[0], evolved[1], evolved[3], evolved[4]]);
        let north_east = self.join_unchecked([evolved[1], evolved[2], evolved[4], evolved[5]]);
        let south_west = self.join_unchecked([evolved[3], evolved[4], evolved[6], evolved[7]]);
        let south_east = self.join_unchecked([evolved[4], evolved[5], evolved[7], evolved[8]]);

        let north_west = self.future_unchecked(north_west);
        let north_east = self.future_unchecked(north_east);
        let south_west = self.future_unchecked(south_west);
        let south_east = self.future_unchecked(south_east);
        self.join_unchecked([north_west, north_east, south_west, south_east])
    }

    fn partial_future(&mut self, node: HashlifeNodeId, jump_exponent: u32) -> HashlifeNodeId {
        let overlapping = self.overlapping_nine(node);
        let evolved = overlapping.map(|part| self.future_pow2_unchecked(part, jump_exponent));
        let children = evolved.map(|part| self.children(part));

        // A partial step performs only the first half of traditional Hashlife's
        // double recursion. The inner quadrants of the nine overlapping
        // results tile the centered half of the original node.
        let north_west = self.join_unchecked([
            children[0][3],
            children[1][2],
            children[3][1],
            children[4][0],
        ]);
        let north_east = self.join_unchecked([
            children[1][3],
            children[2][2],
            children[4][1],
            children[5][0],
        ]);
        let south_west = self.join_unchecked([
            children[3][3],
            children[4][2],
            children[6][1],
            children[7][0],
        ]);
        let south_east = self.join_unchecked([
            children[4][3],
            children[5][2],
            children[7][1],
            children[8][0],
        ]);
        self.join_unchecked([north_west, north_east, south_west, south_east])
    }

    fn overlapping_nine(&mut self, node: HashlifeNodeId) -> [HashlifeNodeId; 9] {
        let [north_west, north_east, south_west, south_east] = self.children(node);
        let nw = self.children(north_west);
        let ne = self.children(north_east);
        let sw = self.children(south_west);
        let se = self.children(south_east);

        let north = self.join_unchecked([nw[1], ne[0], nw[3], ne[2]]);
        let west = self.join_unchecked([nw[2], nw[3], sw[0], sw[1]]);
        let center = self.join_unchecked([nw[3], ne[2], sw[1], se[0]]);
        let east = self.join_unchecked([ne[2], ne[3], se[0], se[1]]);
        let south = self.join_unchecked([sw[1], se[0], sw[3], se[2]]);

        [
            north_west, north, north_east, west, center, east, south_west, south, south_east,
        ]
    }

    fn is_alive_at(&self, node: HashlifeNodeId, x: u32, y: u32) -> bool {
        let level = self.level(node);
        if level == 0 {
            return self.population(node) == 1;
        }

        let half = 1_u32 << (level - 1);
        let east = x >= half;
        let south = y >= half;
        let index = match (south, east) {
            (false, false) => 0,
            (false, true) => 1,
            (true, false) => 2,
            (true, true) => 3,
        };
        let child_x = if east { x - half } else { x };
        let child_y = if south { y - half } else { y };
        self.is_alive_at(self.children(node)[index], child_x, child_y)
    }

    fn build_from_cells(
        &mut self,
        cells: &[Cell],
        origin_x: i128,
        origin_y: i128,
        level: u32,
    ) -> HashlifeNodeId {
        let mut root = self
            .empty(level)
            .expect("engine-created root levels are always supported");
        let side = 1_u128 << level;

        for cell in cells {
            let relative_x = i128::from(cell.x) - origin_x;
            let relative_y = i128::from(cell.y) - origin_y;
            debug_assert!(relative_x >= 0 && relative_y >= 0);
            let x = relative_x as u128;
            let y = relative_y as u128;
            debug_assert!(x < side && y < side);
            root = self.set_alive(root, level, x, y);
        }
        root
    }

    fn set_alive(&mut self, node: HashlifeNodeId, level: u32, x: u128, y: u128) -> HashlifeNodeId {
        if level == 0 {
            return self.live_cell();
        }

        let half = 1_u128 << (level - 1);
        let east = x >= half;
        let south = y >= half;
        let index = match (south, east) {
            (false, false) => 0,
            (false, true) => 1,
            (true, false) => 2,
            (true, true) => 3,
        };
        let child_x = if east { x - half } else { x };
        let child_y = if south { y - half } else { y };
        let mut children = self.children(node);
        children[index] = self.set_alive(children[index], level - 1, child_x, child_y);
        self.join_unchecked(children)
    }

    fn collect_cells(
        &self,
        node: HashlifeNodeId,
        origin_x: i128,
        origin_y: i128,
        output: &mut Vec<Cell>,
    ) {
        if self.population(node) == 0 {
            return;
        }
        let level = self.level(node);
        if level == 0 {
            let x = i64::try_from(origin_x)
                .expect("live Hashlife x coordinate must fit the shared Cell model");
            let y = i64::try_from(origin_y)
                .expect("live Hashlife y coordinate must fit the shared Cell model");
            output.push(Cell::new(x, y));
            return;
        }

        let half = 1_i128 << (level - 1);
        let [north_west, north_east, south_west, south_east] = self.children(node);
        self.collect_cells(north_west, origin_x, origin_y, output);
        self.collect_cells(north_east, origin_x + half, origin_y, output);
        self.collect_cells(south_west, origin_x, origin_y + half, output);
        self.collect_cells(south_east, origin_x + half, origin_y + half, output);
    }

    fn estimated_heap_bytes(&self) -> usize {
        self.nodes
            .capacity()
            .saturating_mul(std::mem::size_of::<Node>())
            .saturating_add(
                self.nodes_by_key
                    .capacity()
                    .saturating_mul(std::mem::size_of::<(NodeKey, HashlifeNodeId)>() + 1),
            )
            .saturating_add(
                self.empty_nodes
                    .capacity()
                    .saturating_mul(std::mem::size_of::<HashlifeNodeId>()),
            )
            .saturating_add(
                self.future_cache.capacity().saturating_mul(
                    std::mem::size_of::<((HashlifeNodeId, u32), HashlifeNodeId)>() + 1,
                ),
            )
    }
}

impl Default for HashlifeInterner {
    fn default() -> Self {
        Self::new()
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct HashlifeStats {
    pub generation: u64,
    pub population: usize,
    pub unique_nodes: usize,
    pub intern_hits: u64,
    pub intern_misses: u64,
    pub future_cache_entries: usize,
    pub future_cache_hits: u64,
    pub future_cache_misses: u64,
    pub hashlife_jumps: u64,
    pub full_hashlife_jumps: u64,
    pub partial_hashlife_jumps: u64,
    pub jumped_generations: u64,
    pub fallback_generations: u64,
    pub root_level: u32,
}

#[derive(Debug, Clone)]
pub struct HashlifeEngine {
    generation: u64,
    interner: HashlifeInterner,
    root: HashlifeNodeId,
    origin_x: i128,
    origin_y: i128,
    hashlife_jumps: u64,
    full_hashlife_jumps: u64,
    partial_hashlife_jumps: u64,
    jumped_generations: u64,
    fallback_generations: u64,
    peak_heap_bytes: usize,
}

impl HashlifeEngine {
    pub fn from_pattern(pattern: &Pattern) -> Result<Self, HashlifeError> {
        Self::from_cells(pattern.cells().iter().copied())
    }

    pub fn from_cells<I>(cells: I) -> Result<Self, HashlifeError>
    where
        I: IntoIterator<Item = Cell>,
    {
        let cells = cells.into_iter().collect::<Vec<_>>();
        let (origin_x, origin_y, level) = minimal_layout(&cells)?;
        let mut interner = HashlifeInterner::new();
        let root = interner.build_from_cells(&cells, origin_x, origin_y, level);
        let peak_heap_bytes = interner.estimated_heap_bytes();

        Ok(Self {
            generation: 0,
            interner,
            root,
            origin_x,
            origin_y,
            hashlife_jumps: 0,
            full_hashlife_jumps: 0,
            partial_hashlife_jumps: 0,
            jumped_generations: 0,
            fallback_generations: 0,
            peak_heap_bytes,
        })
    }

    pub fn stats(&self) -> HashlifeStats {
        HashlifeStats {
            generation: self.generation,
            population: self.population(),
            unique_nodes: self.interner.unique_node_count(),
            intern_hits: self.interner.intern_hits(),
            intern_misses: self.interner.intern_misses(),
            future_cache_entries: self.interner.future_cache_entries(),
            future_cache_hits: self.interner.future_hits(),
            future_cache_misses: self.interner.future_misses(),
            hashlife_jumps: self.hashlife_jumps,
            full_hashlife_jumps: self.full_hashlife_jumps,
            partial_hashlife_jumps: self.partial_hashlife_jumps,
            jumped_generations: self.jumped_generations,
            fallback_generations: self.fallback_generations,
            root_level: self.interner.level(self.root),
        }
    }

    pub fn interner(&self) -> &HashlifeInterner {
        &self.interner
    }

    /// Restores generation zero while retaining canonical nodes and memoized
    /// futures. This is used for explicit warm-cache benchmark samples.
    pub fn reset_pattern(&mut self, pattern: &Pattern) -> Result<(), HashlifeError> {
        let cells = pattern.cells();
        let (origin_x, origin_y, level) = minimal_layout(cells)?;
        self.root = self
            .interner
            .build_from_cells(cells, origin_x, origin_y, level);
        self.origin_x = origin_x;
        self.origin_y = origin_y;
        self.generation = 0;
        self.hashlife_jumps = 0;
        self.full_hashlife_jumps = 0;
        self.partial_hashlife_jumps = 0;
        self.jumped_generations = 0;
        self.fallback_generations = 0;
        self.update_peak_heap(0);
        Ok(())
    }

    fn advance_internal(&mut self, generations: u64) {
        let mut remaining = generations;
        while remaining > 0 {
            if self.population() == 0 {
                self.generation += remaining;
                self.hashlife_jumps += 1;
                self.full_hashlife_jumps += 1;
                self.jumped_generations += remaining;
                break;
            }

            let cells = self.live_cells();
            let largest_supported_jump = 1_u64 << (MAX_ROOT_LEVEL - 2);
            let jump = largest_power_of_two(remaining.min(largest_supported_jump));
            if let Some((origin_x, origin_y, level)) = jump_layout(&cells, jump) {
                let jump_exponent = jump.trailing_zeros();
                self.root = self
                    .interner
                    .build_from_cells(&cells, origin_x, origin_y, level);
                self.origin_x = origin_x;
                self.origin_y = origin_y;
                self.root = self
                    .interner
                    .future_pow2(self.root, jump_exponent)
                    .expect("jump layouts always create a level-two-or-greater root");
                let centered_offset = 1_i128 << (level - 2);
                self.origin_x += centered_offset;
                self.origin_y += centered_offset;
                self.generation += jump;
                remaining -= jump;
                self.hashlife_jumps += 1;
                if level == jump_exponent + 2 {
                    self.full_hashlife_jumps += 1;
                } else {
                    self.partial_hashlife_jumps += 1;
                }
                self.jumped_generations += jump;
                self.update_peak_heap(cells.capacity().saturating_mul(std::mem::size_of::<Cell>()));
            } else {
                self.advance_with_sparse_fallback(&cells, remaining);
                remaining = 0;
            }
        }
    }

    fn advance_with_sparse_fallback(&mut self, cells: &[Cell], generations: u64) {
        let mut sparse = SparseEngine::from_cells(cells.iter().copied());
        sparse.advance(generations);
        let evolved = sparse.live_cells();
        let temporary_bytes = sparse.memory_usage().peak_heap_bytes().saturating_add(
            evolved
                .capacity()
                .saturating_mul(std::mem::size_of::<Cell>()),
        );
        self.rebuild_minimal(&evolved);
        self.generation += generations;
        self.fallback_generations += generations;
        self.update_peak_heap(temporary_bytes);
    }

    fn rebuild_minimal(&mut self, cells: &[Cell]) {
        let (origin_x, origin_y, level) =
            minimal_layout(cells).expect("Cell coordinates always fit a level-64 root");
        self.root = self
            .interner
            .build_from_cells(cells, origin_x, origin_y, level);
        self.origin_x = origin_x;
        self.origin_y = origin_y;
    }

    fn update_peak_heap(&mut self, temporary_bytes: usize) {
        self.peak_heap_bytes = self.peak_heap_bytes.max(
            self.interner
                .estimated_heap_bytes()
                .saturating_add(temporary_bytes),
        );
    }
}

impl Engine for HashlifeEngine {
    fn name(&self) -> &'static str {
        "hashlife"
    }

    fn generation(&self) -> u64 {
        self.generation
    }

    fn population(&self) -> usize {
        self.interner.population(self.root)
    }

    fn bounding_box(&self) -> Option<BoundingBox> {
        BoundingBox::from_cells_iter(self.live_cells())
    }

    fn live_cells(&self) -> Vec<Cell> {
        let mut cells = Vec::with_capacity(self.population());
        self.interner
            .collect_cells(self.root, self.origin_x, self.origin_y, &mut cells);
        cells.sort_unstable();
        cells
    }

    fn step(&mut self) {
        self.advance_internal(1);
    }

    fn advance(&mut self, generations: u64) {
        self.advance_internal(generations);
    }

    fn memory_usage(&self) -> MemoryUsage {
        let current = self.interner.estimated_heap_bytes();
        MemoryUsage::new(
            current,
            self.peak_heap_bytes.max(current),
            "arena-and-cache-capacity-estimate",
        )
    }

    fn metrics(&self) -> Vec<(String, String)> {
        let stats = self.stats();
        vec![
            ("unique_nodes".to_string(), stats.unique_nodes.to_string()),
            ("intern_hits".to_string(), stats.intern_hits.to_string()),
            ("intern_misses".to_string(), stats.intern_misses.to_string()),
            (
                "future_cache_entries".to_string(),
                stats.future_cache_entries.to_string(),
            ),
            (
                "future_cache_hits".to_string(),
                stats.future_cache_hits.to_string(),
            ),
            (
                "future_cache_misses".to_string(),
                stats.future_cache_misses.to_string(),
            ),
            (
                "hashlife_jumps".to_string(),
                stats.hashlife_jumps.to_string(),
            ),
            (
                "full_hashlife_jumps".to_string(),
                stats.full_hashlife_jumps.to_string(),
            ),
            (
                "partial_hashlife_jumps".to_string(),
                stats.partial_hashlife_jumps.to_string(),
            ),
            (
                "jumped_generations".to_string(),
                stats.jumped_generations.to_string(),
            ),
            (
                "fallback_generations".to_string(),
                stats.fallback_generations.to_string(),
            ),
            ("root_level".to_string(), stats.root_level.to_string()),
        ]
    }
}

fn minimal_layout(cells: &[Cell]) -> Result<(i128, i128, u32), HashlifeError> {
    let Some(bounds) = BoundingBox::from_cells(cells) else {
        return Ok((0, 0, MIN_ROOT_LEVEL));
    };
    let width = span(bounds.min_x, bounds.max_x);
    let height = span(bounds.min_y, bounds.max_y);
    let required_side = width.max(height).max(1_u128 << MIN_ROOT_LEVEL);
    let level = ceil_log2(required_side).max(MIN_ROOT_LEVEL);
    if level > MAX_ROOT_LEVEL {
        return Err(HashlifeError::LevelTooLarge(level));
    }
    let side = 1_i128 << level;
    Ok(centered_layout(bounds, side, level))
}

fn jump_layout(cells: &[Cell], jump: u64) -> Option<(i128, i128, u32)> {
    debug_assert!(jump.is_power_of_two());
    let jump_level = jump.trailing_zeros();

    let Some(bounds) = BoundingBox::from_cells(cells) else {
        return Some((0, 0, jump_level.checked_add(2)?));
    };
    let pattern_span = span(bounds.min_x, bounds.max_x).max(span(bounds.min_y, bounds.max_y));
    // The returned node is the centered half of the root. Its side must
    // contain the initial span plus a half-jump margin on both sides, matching
    // Conway Life's c/2 orthogonal propagation bound. A one-generation step
    // gets one full cell of margin per side because births can expand the
    // bounding box immediately.
    let propagation_span = u128::from(jump.max(2));
    let required_output_side = pattern_span.checked_add(propagation_span)?;
    let output_level = ceil_log2(required_output_side);
    let level = output_level
        .checked_add(1)?
        .max(jump_level.checked_add(2)?)
        .max(MIN_ROOT_LEVEL);
    if level > MAX_ROOT_LEVEL {
        return None;
    }

    let side = 1_i128 << level;
    Some(centered_layout(bounds, side, level))
}

fn centered_layout(bounds: BoundingBox, side: i128, level: u32) -> (i128, i128, u32) {
    let width = i128::from(bounds.max_x) - i128::from(bounds.min_x) + 1;
    let height = i128::from(bounds.max_y) - i128::from(bounds.min_y) + 1;
    let origin_x = i128::from(bounds.min_x) - (side - width) / 2;
    let origin_y = i128::from(bounds.min_y) - (side - height) / 2;
    (origin_x, origin_y, level)
}

fn span(minimum: i64, maximum: i64) -> u128 {
    (i128::from(maximum) - i128::from(minimum) + 1) as u128
}

fn ceil_log2(value: u128) -> u32 {
    if value <= 1 {
        0
    } else {
        u128::BITS - (value - 1).leading_zeros()
    }
}

fn largest_power_of_two(value: u64) -> u64 {
    debug_assert!(value > 0);
    1_u64 << (u64::BITS - 1 - value.leading_zeros())
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeSet;

    use crate::generators;
    use crate::patterns;

    use super::{Engine, HashlifeEngine, HashlifeInterner};
    use crate::engine::SparseEngine;

    fn cells<E: Engine>(engine: &E) -> BTreeSet<crate::Cell> {
        engine.live_cells().into_iter().collect()
    }

    #[test]
    fn interner_returns_stable_identity_for_identical_regions() {
        let mut interner = HashlifeInterner::new();
        let dead = interner.dead_cell();
        let live = interner.live_cell();
        let first = interner
            .join([dead, live, live, dead])
            .expect("child levels match");
        let second = interner
            .join([dead, live, live, dead])
            .expect("child levels match");

        assert_eq!(first, second);
        assert_eq!(interner.population(first), 2);
        assert!(interner.intern_hits() > 0);
    }

    #[test]
    fn memoized_future_moves_a_glider_four_generations() {
        let pattern = patterns::glider();
        let expected = pattern.translated(1, 1);
        let mut engine = HashlifeEngine::from_pattern(&pattern).expect("pattern should fit");

        engine.advance(4);

        assert_eq!(cells(&engine), expected.cells().iter().copied().collect());
        assert_eq!(engine.generation(), 4);
        assert_eq!(engine.stats().hashlife_jumps, 1);
        assert_eq!(engine.stats().fallback_generations, 0);
        assert!(engine.stats().future_cache_entries > 0);
    }

    #[test]
    fn recursive_jump_matches_sparse_on_a_nontrivial_seed() {
        let pattern = generators::random_dense("hashlife-random", 19, 8, 8, 0.35)
            .expect("pattern should generate");
        let mut hashlife = HashlifeEngine::from_pattern(&pattern).expect("pattern should fit");
        let mut sparse = SparseEngine::from_pattern(&pattern);

        hashlife.advance(16);
        sparse.advance(16);

        assert_eq!(cells(&hashlife), cells(&sparse));
        assert_eq!(hashlife.stats().jumped_generations, 16);
        assert!(hashlife.stats().future_cache_hits > 0);
    }

    #[test]
    fn partial_jump_preserves_correctness_when_the_pattern_is_wide() {
        let pattern =
            generators::random_dense("wide", 7, 16, 8, 0.3).expect("pattern should generate");
        let mut hashlife = HashlifeEngine::from_pattern(&pattern).expect("pattern should fit");
        let mut sparse = SparseEngine::from_pattern(&pattern);

        hashlife.advance(4);
        sparse.advance(4);

        assert_eq!(cells(&hashlife), cells(&sparse));
        assert_eq!(hashlife.stats().hashlife_jumps, 1);
        assert_eq!(hashlife.stats().partial_hashlife_jumps, 1);
        assert_eq!(hashlife.stats().fallback_generations, 0);
    }

    #[test]
    fn partial_and_composed_jumps_match_sparse_across_step_sizes() {
        let pattern = generators::random_dense("wide-random", 41, 24, 18, 0.28)
            .expect("pattern should generate");

        for generations in [1_u64, 2, 3, 4, 7, 8, 15, 16, 31] {
            let mut hashlife = HashlifeEngine::from_pattern(&pattern).expect("pattern should fit");
            let mut sparse = SparseEngine::from_pattern(&pattern);

            hashlife.advance(generations);
            sparse.advance(generations);

            assert_eq!(
                cells(&hashlife),
                cells(&sparse),
                "partial Hashlife diverged at generation {generations}"
            );
            assert_eq!(hashlife.stats().fallback_generations, 0);
        }
    }

    #[test]
    fn each_chunk_of_a_composed_partial_jump_matches_sparse() {
        let pattern = generators::random_dense("chunked-random", 41, 24, 18, 0.28)
            .expect("pattern should generate");
        let mut hashlife = HashlifeEngine::from_pattern(&pattern).expect("pattern should fit");
        let mut sparse = SparseEngine::from_pattern(&pattern);
        let mut generation = 0;

        for chunk in [16_u64, 8, 4, 2, 1] {
            hashlife.advance(chunk);
            sparse.advance(chunk);
            generation += chunk;
            assert_eq!(
                cells(&hashlife),
                cells(&sparse),
                "partial Hashlife diverged after chunk ending at generation {generation}"
            );
        }
    }

    #[test]
    fn coordinates_beyond_i32_survive_hashlife_jumps() {
        let pattern = patterns::glider().translated(5_000_000_000, -5_000_000_000);
        let expected = pattern.translated(1, 1);
        let mut engine = HashlifeEngine::from_pattern(&pattern).expect("pattern should fit");

        engine.advance(4);

        assert_eq!(cells(&engine), expected.cells().iter().copied().collect());
        assert_eq!(engine.stats().fallback_generations, 0);
    }

    #[test]
    fn huge_glider_jumps_match_the_closed_form_displacement() {
        for generations in [1_u64 << 10, 1_u64 << 20, 1_u64 << 32, 1_u64 << 40] {
            let displacement = i64::try_from(generations / 4)
                .expect("the shipped glider jumps must fit i64 coordinates");
            let expected = patterns::glider().translated(displacement, displacement);
            let mut engine =
                HashlifeEngine::from_pattern(&patterns::glider()).expect("glider should fit");

            engine.advance(generations);

            assert_eq!(cells(&engine), expected.cells().iter().copied().collect());
            assert_eq!(engine.generation(), generations);
            assert_eq!(engine.stats().jumped_generations, generations);
            assert_eq!(engine.stats().fallback_generations, 0);
        }
    }

    #[test]
    fn huge_still_life_and_oscillator_jumps_return_exactly_to_their_seeds() {
        let cases = [
            (patterns::block(), 1_u64 << 50),
            (
                crate::corpus::corpus_workload("pulsar-rle")
                    .expect("embedded pulsar must exist")
                    .pattern()
                    .clone(),
                3 * (1_u64 << 18),
            ),
        ];

        for (pattern, generations) in cases {
            let expected = pattern.cells().iter().copied().collect::<BTreeSet<_>>();
            let mut engine = HashlifeEngine::from_pattern(&pattern).expect("pattern should fit");

            engine.advance(generations);

            assert_eq!(cells(&engine), expected, "{}", pattern.name());
            assert_eq!(engine.generation(), generations);
            assert_eq!(engine.stats().jumped_generations, generations);
            assert_eq!(engine.stats().fallback_generations, 0);
        }
    }

    #[test]
    fn oscillator_jump_uses_canonical_nodes_and_future_cache() {
        let pattern = patterns::blinker();
        let mut engine = HashlifeEngine::from_pattern(&pattern).expect("pattern should fit");

        engine.advance(64);

        assert_eq!(cells(&engine), pattern.cells().iter().copied().collect());
        assert!(engine.stats().intern_hits > 0);
        assert!(engine.stats().future_cache_hits > 0);
        assert!(engine.memory_usage().peak_heap_bytes() > 0);
    }

    #[test]
    fn empty_universe_can_skip_an_arbitrarily_large_generation_count() {
        let pattern = crate::Pattern::new("empty", Vec::new());
        let mut engine = HashlifeEngine::from_pattern(&pattern).expect("empty pattern should fit");

        engine.advance(u64::MAX - 1);

        assert_eq!(engine.generation(), u64::MAX - 1);
        assert_eq!(engine.population(), 0);
        assert_eq!(engine.stats().fallback_generations, 0);
    }
}
