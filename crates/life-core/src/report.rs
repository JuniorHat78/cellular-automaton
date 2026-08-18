use crate::model::BoundingBox;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct MemoryUsage {
    current_heap_bytes: usize,
    peak_heap_bytes: usize,
    method: &'static str,
}

impl MemoryUsage {
    pub const fn new(
        current_heap_bytes: usize,
        peak_heap_bytes: usize,
        method: &'static str,
    ) -> Self {
        Self {
            current_heap_bytes,
            peak_heap_bytes,
            method,
        }
    }

    pub const fn unavailable() -> Self {
        Self::new(0, 0, "unavailable")
    }

    pub const fn current_heap_bytes(self) -> usize {
        self.current_heap_bytes
    }

    pub const fn peak_heap_bytes(self) -> usize {
        self.peak_heap_bytes
    }

    pub const fn method(self) -> &'static str {
        self.method
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EngineReport {
    engine: String,
    generation: u64,
    population: usize,
    bounding_box: Option<BoundingBox>,
    memory: MemoryUsage,
    metrics: Vec<(String, String)>,
}

impl EngineReport {
    pub fn new(
        engine: impl Into<String>,
        generation: u64,
        population: usize,
        bounding_box: Option<BoundingBox>,
        memory: MemoryUsage,
        metrics: Vec<(String, String)>,
    ) -> Self {
        Self {
            engine: engine.into(),
            generation,
            population,
            bounding_box,
            memory,
            metrics,
        }
    }

    pub fn engine(&self) -> &str {
        &self.engine
    }

    pub fn generation(&self) -> u64 {
        self.generation
    }

    pub fn population(&self) -> usize {
        self.population
    }

    pub fn bounding_box(&self) -> Option<BoundingBox> {
        self.bounding_box
    }

    pub fn memory(&self) -> MemoryUsage {
        self.memory
    }

    pub fn metrics(&self) -> &[(String, String)] {
        &self.metrics
    }
}
