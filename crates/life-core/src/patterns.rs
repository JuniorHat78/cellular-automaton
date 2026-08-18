use crate::model::Pattern;

const BUILTIN_NAMES: [&str; 9] = [
    "life-sampler",
    "block",
    "beehive",
    "blinker",
    "toad",
    "glider",
    "lwss",
    "r-pentomino",
    "acorn",
];

pub fn builtin_names() -> &'static [&'static str] {
    &BUILTIN_NAMES
}

pub fn builtin(name: &str) -> Option<Pattern> {
    match name.to_ascii_lowercase().as_str() {
        "life-sampler" | "sampler" => Some(life_sampler()),
        "block" => Some(block()),
        "beehive" => Some(beehive()),
        "blinker" => Some(blinker()),
        "toad" => Some(toad()),
        "glider" => Some(glider()),
        "lwss" | "lightweight-spaceship" => Some(lightweight_spaceship()),
        "r-pentomino" | "rpentomino" => Some(r_pentomino()),
        "acorn" => Some(acorn()),
        _ => None,
    }
}

pub fn life_sampler() -> Pattern {
    let pulsar = crate::rle::parse_rle(
        include_str!("../../../benchmarks/corpus/pulsar.rle"),
        "pulsar",
    )
    .expect("embedded pulsar must remain valid")
    .translated(-6, -6);
    let mut cells = pulsar.cells().to_vec();

    for (index, offset) in [(0, (-30, -9)), (1, (-38, -17)), (2, (-46, -25))] {
        let glider = glider().translated(offset.0 + index * 4, offset.1 + index * 4);
        cells.extend_from_slice(glider.cells());
    }

    cells.extend_from_slice(blinker().translated(25, -8).cells());
    cells.extend_from_slice(toad().translated(24, 2).cells());
    cells.extend_from_slice(beehive().translated(25, 12).cells());
    cells.sort_unstable();
    cells.dedup();
    Pattern::new("life-sampler", cells)
}

pub fn block() -> Pattern {
    Pattern::from_tuples("block", &[(0, 0), (1, 0), (0, 1), (1, 1)])
}

pub fn beehive() -> Pattern {
    Pattern::from_tuples("beehive", &[(1, 0), (2, 0), (0, 1), (3, 1), (1, 2), (2, 2)])
}

pub fn blinker() -> Pattern {
    Pattern::from_tuples("blinker", &[(0, 0), (1, 0), (2, 0)])
}

pub fn toad() -> Pattern {
    Pattern::from_tuples("toad", &[(1, 0), (2, 0), (3, 0), (0, 1), (1, 1), (2, 1)])
}

pub fn glider() -> Pattern {
    Pattern::from_tuples("glider", &[(1, 0), (2, 1), (0, 2), (1, 2), (2, 2)])
}

pub fn lightweight_spaceship() -> Pattern {
    Pattern::from_tuples(
        "lwss",
        &[
            (1, 0),
            (2, 0),
            (3, 0),
            (4, 0),
            (0, 1),
            (4, 1),
            (4, 2),
            (0, 3),
            (3, 3),
        ],
    )
}

pub fn r_pentomino() -> Pattern {
    Pattern::from_tuples("r-pentomino", &[(1, 0), (2, 0), (0, 1), (1, 1), (1, 2)])
}

pub fn acorn() -> Pattern {
    Pattern::from_tuples(
        "acorn",
        &[(1, 0), (3, 1), (0, 2), (1, 2), (4, 2), (5, 2), (6, 2)],
    )
}
