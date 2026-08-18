# Hashlife engine

## Representation

A level-0 node is one dead or live cell. A level-`n` node is a square of side
`2^n`, composed of northwest, northeast, southwest, and southeast level-`n - 1`
children.

`HashlifeInterner` maps leaf/child keys to stable `HashlifeNodeId` values. Node
identity therefore implies structural equality, and repeated empty, periodic,
or translated regions share storage. Public cells use signed 64-bit coordinates;
root origins and layout arithmetic use `i128` internally so subtraction and
centering remain safe at the ends of the public coordinate domain.

## Full and partial future contracts

For a node at level `n >= 2`, `future(node)` returns its centered level-`n - 1`
region after the natural `2^(n - 2)` generations. `future_pow2(node, k)` returns
the same centered region after `2^k` generations, where `k <= n - 2`.

The future cache is keyed by `(node ID, jump exponent)`. The exponent is part of
the logical result: the same canonical node can have different centered futures
after different generation counts.

The level-2 base case applies Conway's rule directly to the central 2-by-2 cells
of a 4-by-4 node. A natural full jump uses the standard double recurrence:

1. construct nine overlapping subnodes;
2. evolve each through its natural half jump;
3. assemble four overlapping intermediate nodes;
4. evolve those through the second half and join their centered results.

For a smaller requested exponent, the partial recurrence evolves the same nine
overlapping subnodes for that exponent once, then joins their inner quadrants.
This avoids falling back merely because a pattern is wider than the requested
jump. The implementation follows the generalized recurrence used by
[Golly's Hashlife engine](https://raw.githubusercontent.com/AlephAlpha/golly/master/gollybase/hlifealgo.cpp),
with background rationale in
[Tomas Rokicki's Hashlife notes](https://sourceforge.net/p/golly/mailman/message/20244977/).

## Engine advancement

An arbitrary generation request is decomposed into descending powers of two.
For each chunk, the engine builds a centered root large enough for both the
pattern span and the propagation margin, computes the requested full or partial
future, and keeps the centered half. A one-generation chunk receives an explicit
one-cell margin on every side.

The implementation supports roots through level 64. Sparse fallback remains a
last-resort correctness path if a requested layout cannot fit that bound, but no
routine or huge checked-in benchmark currently uses it. Reports distinguish
full jumps, partial jumps, jumped generations, and fallback generations.

Empty universes skip the entire remaining generation count immediately.

## Warm-cache behavior

`HashlifeEngine::reset_pattern` restores generation zero and rebuilds the seed
using the existing interner. Canonical nodes and memoized futures survive. The
benchmark session uses this operation outside its timed region for explicit
warm-cache runs. Cold runs construct a fresh engine for every sample.

The arena has no eviction policy, so warm timings and memory represent retained
cache behavior rather than a bounded long-running service.

## Validation and instrumentation

Reports expose unique nodes, interning hits/misses, future-cache entries and
hits/misses, full/partial jump counts, jumped/fallback generations, root level,
and arena/cache capacity estimates.

Correctness coverage includes:

- exact equality with dense and sparse engines on classic, generated, and RLE
  routine workloads;
- wide random patterns across composed and partial jump sizes;
- coordinates beyond the signed 32-bit range;
- closed-form glider displacement through `2^40` generations;
- a stable block through `2^50` and a period-3 pulsar through `3 * 2^18`;
- zero sparse fallback across the checked-in routine and huge benchmark reports.

## Remaining limitations

- Output cells must fit signed 64-bit coordinates even though intermediate root
  origins use `i128`.
- The engine materializes live cells between power-of-two chunks and when taking
  snapshots; very high-population outputs still cost time and memory proportional
  to their population.
- Cache storage grows for the engine lifetime and is not concurrency-aware.
- The huge suite emphasizes structured Life patterns. Large chaotic or weakly
  repetitive inputs need broader profiling before making general claims.
