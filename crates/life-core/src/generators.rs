use std::error::Error;
use std::fmt::{Display, Formatter};

use crate::model::{Cell, Pattern};

#[derive(Debug, Clone, PartialEq)]
pub enum GeneratorError {
    ZeroDimension { width: usize, height: usize },
    RegionTooSmall { width: usize, height: usize },
    ZeroClusters(usize),
    InvalidClusterRadius(i64),
    ProbabilityOutOfRange(f64),
    DimensionTooLarge { name: &'static str, value: usize },
}

impl Display for GeneratorError {
    fn fmt(&self, f: &mut Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::ZeroDimension { width, height } => {
                write!(f, "grid dimensions must be non-zero, got {width}x{height}")
            }
            Self::RegionTooSmall { width, height } => {
                write!(f, "scatter region must be non-zero, got {width}x{height}")
            }
            Self::ZeroClusters(cluster_count) => {
                write!(f, "cluster count must be non-zero, got {cluster_count}")
            }
            Self::InvalidClusterRadius(radius) => {
                write!(f, "cluster radius must be positive, got {radius}")
            }
            Self::ProbabilityOutOfRange(probability) => {
                write!(
                    f,
                    "probability must be between 0.0 and 1.0, got {probability}"
                )
            }
            Self::DimensionTooLarge { name, value } => {
                write!(f, "{name}={value} does not fit into i64 coordinates")
            }
        }
    }
}

impl Error for GeneratorError {}

pub fn random_dense(
    name: impl Into<String>,
    seed: u64,
    width: usize,
    height: usize,
    p_live: f64,
) -> Result<Pattern, GeneratorError> {
    validate_grid(width, height)?;
    validate_probability(p_live)?;

    let mut rng = SplitMix64::new(seed);
    let x_center = centered_offset(width, "width")?;
    let y_center = centered_offset(height, "height")?;
    let mut cells = Vec::new();

    for y in 0..height {
        for x in 0..width {
            if rng.gen_bool(p_live) {
                let x = i64::try_from(x).map_err(|_| GeneratorError::DimensionTooLarge {
                    name: "width",
                    value: width,
                })? - x_center;
                let y = i64::try_from(y).map_err(|_| GeneratorError::DimensionTooLarge {
                    name: "height",
                    value: height,
                })? - y_center;
                cells.push(Cell::new(x, y));
            }
        }
    }

    Ok(Pattern::new(name, cells))
}

pub fn random_sparse(
    name: impl Into<String>,
    seed: u64,
    width: usize,
    height: usize,
    p_live: f64,
) -> Result<Pattern, GeneratorError> {
    random_dense(name, seed, width, height, p_live)
}

pub fn clustered_random(
    name: impl Into<String>,
    seed: u64,
    width: usize,
    height: usize,
    cluster_count: usize,
    cluster_radius: i64,
    p_live: f64,
) -> Result<Pattern, GeneratorError> {
    validate_grid(width, height)?;
    validate_probability(p_live)?;

    if cluster_count == 0 {
        return Err(GeneratorError::ZeroClusters(cluster_count));
    }

    if cluster_radius <= 0 {
        return Err(GeneratorError::InvalidClusterRadius(cluster_radius));
    }

    let width_i64 = i64::try_from(width).map_err(|_| GeneratorError::DimensionTooLarge {
        name: "width",
        value: width,
    })?;
    let height_i64 = i64::try_from(height).map_err(|_| GeneratorError::DimensionTooLarge {
        name: "height",
        value: height,
    })?;
    let x_center = centered_offset(width, "width")?;
    let y_center = centered_offset(height, "height")?;
    let min_x = -x_center;
    let min_y = -y_center;

    let mut rng = SplitMix64::new(seed);
    let mut centers = Vec::with_capacity(cluster_count);
    for _ in 0..cluster_count {
        let center_x = min_x + rng.gen_range_i64(width_i64);
        let center_y = min_y + rng.gen_range_i64(height_i64);
        centers.push(Cell::new(center_x, center_y));
    }

    let radius_sq = i128::from(cluster_radius) * i128::from(cluster_radius);
    let mut cells = Vec::new();

    for y in 0..height {
        for x in 0..width {
            let x = i64::try_from(x).map_err(|_| GeneratorError::DimensionTooLarge {
                name: "width",
                value: width,
            })? - x_center;
            let y = i64::try_from(y).map_err(|_| GeneratorError::DimensionTooLarge {
                name: "height",
                value: height,
            })? - y_center;

            let clustered = centers.iter().any(|center| {
                let dx = i128::from(x) - i128::from(center.x);
                let dy = i128::from(y) - i128::from(center.y);
                dx * dx + dy * dy <= radius_sq
            });

            let probability = if clustered { p_live } else { p_live * 0.1 };
            if rng.gen_bool(probability.min(1.0)) {
                cells.push(Cell::new(x, y));
            }
        }
    }

    Ok(Pattern::new(name, cells))
}

pub fn tile(
    name: impl Into<String>,
    pattern: &Pattern,
    columns: usize,
    rows: usize,
    spacing_x: i64,
    spacing_y: i64,
) -> Pattern {
    pattern.tiled(name, columns, rows, spacing_x, spacing_y)
}

pub fn scatter(
    name: impl Into<String>,
    pattern: &Pattern,
    count: usize,
    region_width: usize,
    region_height: usize,
    seed: u64,
) -> Result<Pattern, GeneratorError> {
    if region_width == 0 || region_height == 0 {
        return Err(GeneratorError::RegionTooSmall {
            width: region_width,
            height: region_height,
        });
    }

    let region_width =
        i64::try_from(region_width).map_err(|_| GeneratorError::DimensionTooLarge {
            name: "region_width",
            value: region_width,
        })?;
    let region_height =
        i64::try_from(region_height).map_err(|_| GeneratorError::DimensionTooLarge {
            name: "region_height",
            value: region_height,
        })?;

    let mut rng = SplitMix64::new(seed);
    let mut cells = Vec::with_capacity(pattern.population() * count);
    let min_x = -(region_width / 2);
    let min_y = -(region_height / 2);

    for _ in 0..count {
        let dx = min_x + rng.gen_range_i64(region_width);
        let dy = min_y + rng.gen_range_i64(region_height);
        cells.extend(
            pattern
                .cells()
                .iter()
                .copied()
                .map(|cell| cell.translate(dx, dy)),
        );
    }

    Ok(Pattern::new(name, cells))
}

fn validate_grid(width: usize, height: usize) -> Result<(), GeneratorError> {
    if width == 0 || height == 0 {
        Err(GeneratorError::ZeroDimension { width, height })
    } else {
        Ok(())
    }
}

fn validate_probability(probability: f64) -> Result<(), GeneratorError> {
    if (0.0..=1.0).contains(&probability) {
        Ok(())
    } else {
        Err(GeneratorError::ProbabilityOutOfRange(probability))
    }
}

fn centered_offset(length: usize, name: &'static str) -> Result<i64, GeneratorError> {
    let length = i64::try_from(length).map_err(|_| GeneratorError::DimensionTooLarge {
        name,
        value: length,
    })?;
    Ok(length / 2)
}

#[derive(Debug, Clone)]
struct SplitMix64 {
    state: u64,
}

impl SplitMix64 {
    fn new(seed: u64) -> Self {
        Self { state: seed }
    }

    fn next_u64(&mut self) -> u64 {
        self.state = self.state.wrapping_add(0x9E3779B97F4A7C15);
        let mut z = self.state;
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58476D1CE4E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D049BB133111EB);
        z ^ (z >> 31)
    }

    fn next_f64(&mut self) -> f64 {
        let bits = self.next_u64() >> 11;
        bits as f64 / ((1u64 << 53) as f64)
    }

    fn gen_bool(&mut self, probability: f64) -> bool {
        self.next_f64() < probability
    }

    fn gen_range_i64(&mut self, upper_exclusive: i64) -> i64 {
        debug_assert!(upper_exclusive > 0);
        let upper = upper_exclusive as u32;
        (self.next_u64() % upper as u64) as i64
    }
}

#[cfg(test)]
mod tests {
    use super::{GeneratorError, clustered_random, random_dense, scatter, tile};
    use crate::patterns;

    #[test]
    fn random_dense_is_deterministic_for_the_same_seed() {
        let left = random_dense("seeded", 7, 12, 12, 0.35).expect("pattern should generate");
        let right = random_dense("seeded", 7, 12, 12, 0.35).expect("pattern should generate");

        assert_eq!(left, right);
    }

    #[test]
    fn scatter_is_deterministic_for_the_same_seed() {
        let left = scatter("scatter", &patterns::glider(), 8, 40, 40, 11)
            .expect("pattern should generate");
        let right = scatter("scatter", &patterns::glider(), 8, 40, 40, 11)
            .expect("pattern should generate");

        assert_eq!(left, right);
    }

    #[test]
    fn clustered_random_is_deterministic_for_the_same_seed() {
        let left =
            clustered_random("clustered", 19, 32, 32, 3, 5, 0.45).expect("pattern should generate");
        let right =
            clustered_random("clustered", 19, 32, 32, 3, 5, 0.45).expect("pattern should generate");

        assert_eq!(left, right);
    }

    #[test]
    fn tile_repeats_pattern_population() {
        let tiled = tile("blinkers", &patterns::blinker(), 3, 2, 5, 5);
        assert_eq!(tiled.population(), patterns::blinker().population() * 6);
    }

    #[test]
    fn invalid_probability_is_rejected() {
        let error = random_dense("bad", 1, 4, 4, 1.5).expect_err("probability should be rejected");

        assert_eq!(error, GeneratorError::ProbabilityOutOfRange(1.5));
    }

    #[test]
    fn invalid_cluster_count_is_rejected() {
        let error = clustered_random("bad-cluster", 1, 8, 8, 0, 3, 0.4)
            .expect_err("cluster count should be rejected");

        assert_eq!(error, GeneratorError::ZeroClusters(0));
    }
}
