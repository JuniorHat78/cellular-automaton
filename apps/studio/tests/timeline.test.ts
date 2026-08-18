import assert from "node:assert/strict";
import { describe, it } from "node:test";

import { Timeline, type TimelineAdapter } from "../src/engine/timeline.js";

class FakeAdapter implements TimelineAdapter {
  currentGeneration = 0n;
  cells = new Set<string>();

  generation(): bigint {
    return this.currentGeneration;
  }

  applyPatch(alive: BigInt64Array, dead: BigInt64Array): void {
    for (let index = 0; index < dead.length; index += 2) {
      this.cells.delete(`${String(dead[index])},${String(dead[index + 1])}`);
    }
    for (let index = 0; index < alive.length; index += 2) {
      this.cells.add(`${String(alive[index])},${String(alive[index + 1])}`);
    }
  }

  loadCells(generation: bigint, cells: BigInt64Array): void {
    this.currentGeneration = generation;
    this.cells.clear();
    this.applyPatch(cells, new BigInt64Array());
  }

  liveCells(): BigInt64Array {
    const values = [...this.cells].sort().flatMap((cell) => cell.split(",").map(BigInt));
    return BigInt64Array.from(values);
  }
}

describe("Timeline", () => {
  it("moves through exact deltas in both directions", () => {
    const adapter = new FakeAdapter();
    adapter.loadCells(1n, BigInt64Array.from([1n, 0n]));
    const timeline = new Timeline(adapter, 4096);
    timeline.recordDelta(
      0n,
      1n,
      BigInt64Array.from([1n, 0n]),
      new BigInt64Array(),
    );

    timeline.seek(0);
    assert.equal(adapter.currentGeneration, 0n);
    assert.deepEqual([...adapter.cells], []);
    timeline.seek(1);
    assert.equal(adapter.currentGeneration, 1n);
    assert.deepEqual([...adapter.cells], ["1,0"]);
  });

  it("discards the future when recording from the past", () => {
    const adapter = new FakeAdapter();
    const timeline = new Timeline(adapter, 4096);
    timeline.recordDelta(0n, 0n, BigInt64Array.from([0n, 0n]), new BigInt64Array());
    timeline.recordDelta(0n, 0n, BigInt64Array.from([1n, 0n]), new BigInt64Array());
    timeline.seek(1);

    const result = timeline.recordDelta(
      0n,
      0n,
      BigInt64Array.from([2n, 0n]),
      new BigInt64Array(),
    );
    assert.equal(result.discardedFuture, true);
    assert.equal(timeline.summary().length, 2);
  });

  it("never exceeds its byte budget", () => {
    const adapter = new FakeAdapter();
    const timeline = new Timeline(adapter, 128);
    const result = timeline.recordDelta(
      0n,
      1n,
      BigInt64Array.from({ length: 10 }, (_, index) => BigInt(index)),
      BigInt64Array.from({ length: 10 }, (_, index) => BigInt(index)),
    );

    assert.equal(result.recorded, false);
    assert.equal(timeline.summary().usedBytes, 0);
    assert.equal(timeline.summary().hasRewindGap, true);
  });

  it("crosses jump checkpoints without intermediate states", () => {
    const adapter = new FakeAdapter();
    adapter.loadCells(1_000n, BigInt64Array.from([20n, 20n]));
    const timeline = new Timeline(adapter, 4096);
    timeline.recordJump(
      0n,
      1_000n,
      BigInt64Array.from([0n, 0n]),
      BigInt64Array.from([20n, 20n]),
    );

    timeline.seek(0);
    assert.equal(adapter.currentGeneration, 0n);
    assert.deepEqual([...adapter.cells], ["0,0"]);
    timeline.seek(1);
    assert.equal(adapter.currentGeneration, 1_000n);
    assert.deepEqual([...adapter.cells], ["20,20"]);
  });
});
