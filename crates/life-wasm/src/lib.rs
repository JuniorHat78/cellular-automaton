use js_sys::BigInt64Array;
use life_core::{
    AdaptiveEngine, AdvanceOutcome, Cell, CellEdit, EditBatch, Engine, GenerationDelta, Pattern,
    parse_rle, patterns, serialize_rle,
};
use wasm_bindgen::prelude::*;

const MAX_RANDOM_FILL_CELLS: u128 = 10_000_000;

#[wasm_bindgen]
pub struct StudioEngine {
    engine: AdaptiveEngine,
    seed: Vec<Cell>,
    last_delta: GenerationDelta,
    last_advance_was_jump: bool,
}

#[wasm_bindgen]
impl StudioEngine {
    #[wasm_bindgen(constructor)]
    pub fn new() -> Self {
        Self::from_pattern(patterns::life_sampler())
    }

    #[wasm_bindgen(js_name = blank)]
    pub fn blank() -> Self {
        Self::from_pattern(Pattern::new("blank", Vec::new()))
    }

    #[wasm_bindgen(js_name = loadCells)]
    pub fn load_cells(
        &mut self,
        generation: u64,
        coordinates: BigInt64Array,
    ) -> Result<(), JsValue> {
        let cells = cells_from_array(&coordinates)?;
        self.engine.replace(generation, cells.clone());
        self.seed = cells;
        self.last_delta = empty_delta(generation);
        self.last_advance_was_jump = false;
        Ok(())
    }

    #[wasm_bindgen(js_name = loadDocument)]
    pub fn load_document(
        &mut self,
        generation: u64,
        seed_coordinates: BigInt64Array,
        current_coordinates: BigInt64Array,
    ) -> Result<(), JsValue> {
        self.seed = cells_from_array(&seed_coordinates)?;
        let current = cells_from_array(&current_coordinates)?;
        self.engine.replace(generation, current);
        self.last_delta = empty_delta(generation);
        self.last_advance_was_jump = false;
        Ok(())
    }

    #[wasm_bindgen(js_name = loadRle)]
    pub fn load_rle(&mut self, source: &str, fallback_name: &str) -> Result<(), JsValue> {
        let pattern = parse_rle(source, fallback_name).map_err(js_error)?;
        self.seed = pattern.cells().to_vec();
        self.engine.replace(0, self.seed.clone());
        self.last_delta = empty_delta(0);
        self.last_advance_was_jump = false;
        Ok(())
    }

    pub fn reset(&mut self) {
        self.engine.replace(0, self.seed.clone());
        self.last_delta = empty_delta(0);
        self.last_advance_was_jump = false;
    }

    #[wasm_bindgen(js_name = setCurrentAsSeed)]
    pub fn set_current_as_seed(&mut self) {
        self.seed = self.engine.live_cells();
        self.engine.replace(0, self.seed.clone());
        self.last_delta = empty_delta(0);
        self.last_advance_was_jump = false;
    }

    pub fn generation(&self) -> u64 {
        self.engine.generation()
    }

    pub fn population(&self) -> usize {
        self.engine.population()
    }

    #[wasm_bindgen(js_name = liveCells)]
    pub fn live_cells(&self) -> BigInt64Array {
        cells_to_array(&self.engine.live_cells())
    }

    #[wasm_bindgen(js_name = seedCells)]
    pub fn seed_cells(&self) -> BigInt64Array {
        cells_to_array(&self.seed)
    }

    #[wasm_bindgen(js_name = bornCells)]
    pub fn born_cells(&self) -> BigInt64Array {
        cells_to_array(&self.last_delta.born)
    }

    #[wasm_bindgen(js_name = diedCells)]
    pub fn died_cells(&self) -> BigInt64Array {
        cells_to_array(&self.last_delta.died)
    }

    pub fn step(&mut self) -> Result<(), JsValue> {
        self.last_delta = self.engine.try_step().map_err(js_error)?;
        self.last_advance_was_jump = false;
        Ok(())
    }

    pub fn advance(&mut self, generations: u64) -> Result<(), JsValue> {
        let outcome = self.engine.try_advance(generations).map_err(js_error)?;
        match outcome {
            AdvanceOutcome::Stepped(deltas) => {
                self.last_delta = deltas
                    .into_iter()
                    .last()
                    .unwrap_or_else(|| empty_delta(self.engine.generation()));
                self.last_advance_was_jump = false;
            }
            AdvanceOutcome::Jumped {
                from_generation,
                to_generation,
            } => {
                self.last_delta = GenerationDelta {
                    from_generation,
                    to_generation,
                    born: Vec::new(),
                    died: Vec::new(),
                };
                self.last_advance_was_jump = true;
            }
        }
        Ok(())
    }

    #[wasm_bindgen(js_name = lastAdvanceWasJump)]
    pub fn last_advance_was_jump(&self) -> bool {
        self.last_advance_was_jump
    }

    #[wasm_bindgen(js_name = applyPatch)]
    pub fn apply_patch(
        &mut self,
        alive: BigInt64Array,
        dead: BigInt64Array,
    ) -> Result<(), JsValue> {
        let mut edits = cells_from_array(&alive)?
            .into_iter()
            .map(CellEdit::alive)
            .collect::<Vec<_>>();
        edits.extend(cells_from_array(&dead)?.into_iter().map(CellEdit::dead));
        self.last_delta = self.engine.apply_edits(&EditBatch::new(edits));
        self.last_advance_was_jump = false;
        Ok(())
    }

    #[wasm_bindgen(js_name = randomFill)]
    pub fn random_fill(
        &mut self,
        min_x: i64,
        min_y: i64,
        max_x: i64,
        max_y: i64,
        density_ppm: u32,
        seed: u64,
    ) -> Result<(), JsValue> {
        if min_x > max_x || min_y > max_y || density_ppm > 1_000_000 {
            return Err(JsValue::from_str("invalid random-fill bounds or density"));
        }
        let width = (i128::from(max_x) - i128::from(min_x) + 1) as u128;
        let height = (i128::from(max_y) - i128::from(min_y) + 1) as u128;
        if width.saturating_mul(height) > MAX_RANDOM_FILL_CELLS {
            return Err(JsValue::from_str(
                "random fill is limited to 10,000,000 candidate cells",
            ));
        }

        let mut state = seed;
        let mut edits = Vec::new();
        for y in min_y..=max_y {
            for x in min_x..=max_x {
                let alive = splitmix64(&mut state) % 1_000_000 < u64::from(density_ppm);
                edits.push(CellEdit::set(Cell::new(x, y), alive));
            }
        }
        self.last_delta = self.engine.apply_edits(&EditBatch::new(edits));
        self.last_advance_was_jump = false;
        Ok(())
    }

    #[wasm_bindgen(js_name = exportRle)]
    pub fn export_rle(&self, name: &str) -> String {
        serialize_rle(&Pattern::new(name, self.engine.live_cells()))
    }
}

impl StudioEngine {
    fn from_pattern(pattern: Pattern) -> Self {
        let seed = pattern.cells().to_vec();
        Self {
            engine: AdaptiveEngine::from_cells(seed.clone()),
            seed,
            last_delta: empty_delta(0),
            last_advance_was_jump: false,
        }
    }
}

impl Default for StudioEngine {
    fn default() -> Self {
        Self::new()
    }
}

fn cells_from_array(array: &BigInt64Array) -> Result<Vec<Cell>, JsValue> {
    let length = usize::try_from(array.length())
        .map_err(|_| JsValue::from_str("coordinate buffer is too large"))?;
    if length % 2 != 0 {
        return Err(JsValue::from_str(
            "coordinate buffer must contain interleaved x/y pairs",
        ));
    }
    let mut values = vec![0_i64; length];
    array.copy_to(&mut values);
    Ok(values
        .chunks_exact(2)
        .map(|pair| Cell::new(pair[0], pair[1]))
        .collect())
}

fn cells_to_array(cells: &[Cell]) -> BigInt64Array {
    let mut values = Vec::with_capacity(cells.len().saturating_mul(2));
    for cell in cells {
        values.push(cell.x);
        values.push(cell.y);
    }
    BigInt64Array::from(values.as_slice())
}

fn empty_delta(generation: u64) -> GenerationDelta {
    GenerationDelta {
        from_generation: generation,
        to_generation: generation,
        born: Vec::new(),
        died: Vec::new(),
    }
}

fn js_error(error: impl std::fmt::Display) -> JsValue {
    JsValue::from_str(&error.to_string())
}

fn splitmix64(state: &mut u64) -> u64 {
    *state = state.wrapping_add(0x9e37_79b9_7f4a_7c15);
    let mut value = *state;
    value = (value ^ (value >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
    value = (value ^ (value >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
    value ^ (value >> 31)
}

#[cfg(test)]
mod tests {
    use super::splitmix64;

    #[test]
    fn splitmix_is_deterministic_and_changes_state() {
        let mut left = 42;
        let mut right = 42;
        let values = (0..4).map(|_| splitmix64(&mut left)).collect::<Vec<_>>();
        let same = (0..4).map(|_| splitmix64(&mut right)).collect::<Vec<_>>();
        assert_eq!(values, same);
        assert_ne!(values[0], values[1]);
    }
}
