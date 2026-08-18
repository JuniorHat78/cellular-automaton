use std::collections::BTreeSet;

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Cell {
    pub x: i64,
    pub y: i64,
}

impl Cell {
    pub const fn new(x: i64, y: i64) -> Self {
        Self { x, y }
    }

    pub const fn translate(self, dx: i64, dy: i64) -> Self {
        Self {
            x: self.x.saturating_add(dx),
            y: self.y.saturating_add(dy),
        }
    }

    pub const fn checked_translate(self, dx: i64, dy: i64) -> Option<Self> {
        let Some(x) = self.x.checked_add(dx) else {
            return None;
        };
        let Some(y) = self.y.checked_add(dy) else {
            return None;
        };
        Some(Self { x, y })
    }

    pub fn neighbors(self) -> impl Iterator<Item = Self> {
        const OFFSETS: [(i64, i64); 8] = [
            (-1, -1),
            (0, -1),
            (1, -1),
            (-1, 0),
            (1, 0),
            (-1, 1),
            (0, 1),
            (1, 1),
        ];
        OFFSETS
            .into_iter()
            .filter_map(move |(dx, dy)| self.checked_translate(dx, dy))
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct BoundingBox {
    pub min_x: i64,
    pub max_x: i64,
    pub min_y: i64,
    pub max_y: i64,
}

impl BoundingBox {
    pub const fn new(min_x: i64, max_x: i64, min_y: i64, max_y: i64) -> Self {
        Self {
            min_x,
            max_x,
            min_y,
            max_y,
        }
    }

    pub fn from_cells(cells: &[Cell]) -> Option<Self> {
        Self::from_cells_iter(cells.iter().copied())
    }

    pub fn from_cells_iter<I>(cells: I) -> Option<Self>
    where
        I: IntoIterator<Item = Cell>,
    {
        let mut cells = cells.into_iter();
        let first = cells.next()?;

        let mut min_x = first.x;
        let mut max_x = first.x;
        let mut min_y = first.y;
        let mut max_y = first.y;

        for cell in cells {
            min_x = min_x.min(cell.x);
            max_x = max_x.max(cell.x);
            min_y = min_y.min(cell.y);
            max_y = max_y.max(cell.y);
        }

        Some(Self::new(min_x, max_x, min_y, max_y))
    }

    pub fn width(self) -> usize {
        usize::try_from(self.width_u128()).unwrap_or(usize::MAX)
    }

    pub fn height(self) -> usize {
        usize::try_from(self.height_u128()).unwrap_or(usize::MAX)
    }

    pub fn width_u128(self) -> u128 {
        (i128::from(self.max_x) - i128::from(self.min_x) + 1) as u128
    }

    pub fn height_u128(self) -> u128 {
        (i128::from(self.max_y) - i128::from(self.min_y) + 1) as u128
    }

    pub fn expand(self, padding: i64) -> Self {
        Self {
            min_x: self.min_x.saturating_sub(padding),
            max_x: self.max_x.saturating_add(padding),
            min_y: self.min_y.saturating_sub(padding),
            max_y: self.max_y.saturating_add(padding),
        }
    }

    pub fn translate(self, dx: i64, dy: i64) -> Self {
        Self {
            min_x: self.min_x.saturating_add(dx),
            max_x: self.max_x.saturating_add(dx),
            min_y: self.min_y.saturating_add(dy),
            max_y: self.max_y.saturating_add(dy),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Pattern {
    name: String,
    cells: Vec<Cell>,
}

impl Pattern {
    pub fn new(name: impl Into<String>, cells: impl Into<Vec<Cell>>) -> Self {
        Self {
            name: name.into(),
            cells: cells.into(),
        }
    }

    pub fn from_tuples(name: impl Into<String>, tuples: &[(i64, i64)]) -> Self {
        let cells = tuples
            .iter()
            .map(|&(x, y)| Cell::new(x, y))
            .collect::<Vec<_>>();

        Self::new(name, cells)
    }

    pub fn name(&self) -> &str {
        &self.name
    }

    pub fn cells(&self) -> &[Cell] {
        &self.cells
    }

    pub fn population(&self) -> usize {
        self.cells.len()
    }

    pub fn translated(&self, dx: i64, dy: i64) -> Self {
        Self::new(
            self.name.clone(),
            self.cells
                .iter()
                .copied()
                .map(|cell| cell.translate(dx, dy))
                .collect::<Vec<_>>(),
        )
    }

    pub fn tiled(
        &self,
        name: impl Into<String>,
        columns: usize,
        rows: usize,
        spacing_x: i64,
        spacing_y: i64,
    ) -> Self {
        let mut cells = Vec::with_capacity(self.population() * columns * rows);

        for row in 0..rows {
            for column in 0..columns {
                let dx = i64::try_from(column)
                    .unwrap_or(i64::MAX)
                    .saturating_mul(spacing_x);
                let dy = i64::try_from(row)
                    .unwrap_or(i64::MAX)
                    .saturating_mul(spacing_y);

                cells.extend(
                    self.cells
                        .iter()
                        .copied()
                        .map(|cell| cell.translate(dx, dy)),
                );
            }
        }

        Self::new(name, cells)
    }

    pub fn bounding_box(&self) -> Option<BoundingBox> {
        BoundingBox::from_cells(&self.cells)
    }
}

#[cfg(test)]
mod tests {
    use super::{BoundingBox, Cell};

    #[test]
    fn bounding_box_spans_the_full_i64_coordinate_domain_without_wrapping() {
        let bounds = BoundingBox::new(i64::MIN, i64::MAX, 0, 0);

        assert_eq!(bounds.width_u128(), 1_u128 << 64);
        assert_eq!(bounds.width(), usize::MAX);
    }

    #[test]
    fn neighbors_skip_coordinates_outside_the_i64_model() {
        let corner = Cell::new(i64::MAX, i64::MAX);
        let neighbors = corner.neighbors().collect::<Vec<_>>();

        assert_eq!(
            neighbors,
            vec![
                Cell::new(i64::MAX - 1, i64::MAX - 1),
                Cell::new(i64::MAX, i64::MAX - 1),
                Cell::new(i64::MAX - 1, i64::MAX),
            ]
        );
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Universe {
    generation: u64,
    live_cells: BTreeSet<Cell>,
}

impl Universe {
    pub fn from_cells<I>(generation: u64, cells: I) -> Self
    where
        I: IntoIterator<Item = Cell>,
    {
        Self {
            generation,
            live_cells: cells.into_iter().collect(),
        }
    }

    pub fn generation(&self) -> u64 {
        self.generation
    }

    pub fn population(&self) -> usize {
        self.live_cells.len()
    }

    pub fn is_empty(&self) -> bool {
        self.live_cells.is_empty()
    }

    pub fn contains(&self, cell: Cell) -> bool {
        self.live_cells.contains(&cell)
    }

    pub fn live_cells(&self) -> Vec<Cell> {
        self.live_cells.iter().copied().collect()
    }

    pub fn bounding_box(&self) -> Option<BoundingBox> {
        BoundingBox::from_cells_iter(self.live_cells.iter().copied())
    }
}
