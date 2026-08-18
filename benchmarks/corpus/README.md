# RLE benchmark corpus

This directory contains small, reviewable Conway Life patterns used as stable
file-backed benchmark inputs. The files are embedded into `life-core` at build
time, so named corpus workloads work regardless of the process working
directory.

The initial corpus intentionally covers different behaviors:

- `diehard.rle`: a finite methuselah that disappears after 130 generations.
- `gosper-glider-gun.rle`: a period-30 glider gun with unbounded output.
- `pentadecathlon.rle`: a compact period-15 oscillator.
- `pulsar.rle`: a larger, highly symmetric period-3 oscillator.

All files use Conway's `B3/S23` rule and the standard Life RLE format. Metadata
such as benchmark generation counts and dense-engine padding lives in
`crates/life-core/src/corpus.rs`; keeping execution policy out of the pattern
files makes the RLE assets useful to other tools.
