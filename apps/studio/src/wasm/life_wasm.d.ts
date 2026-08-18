export default function init(input?: { module_or_path: string | URL | Request }): Promise<unknown>;

export class StudioEngine {
  constructor();
  static blank(): StudioEngine;
  loadCells(generation: bigint, coordinates: BigInt64Array): void;
  loadDocument(generation: bigint, seed: BigInt64Array, current: BigInt64Array): void;
  loadRle(source: string, fallbackName: string): void;
  reset(): void;
  setCurrentAsSeed(): void;
  generation(): bigint;
  population(): number;
  liveCells(): BigInt64Array;
  seedCells(): BigInt64Array;
  bornCells(): BigInt64Array;
  diedCells(): BigInt64Array;
  step(): void;
  advance(generations: bigint): void;
  lastAdvanceWasJump(): boolean;
  applyPatch(alive: BigInt64Array, dead: BigInt64Array): void;
  randomFill(
    minX: bigint,
    minY: bigint,
    maxX: bigint,
    maxY: bigint,
    densityPpm: number,
    seed: bigint,
  ): void;
  exportRle(name: string): string;
  free(): void;
}
