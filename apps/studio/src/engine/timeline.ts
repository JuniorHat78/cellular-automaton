import type { TimelineSummary } from "./protocol.js";

const ENTRY_OVERHEAD_BYTES = 96;

interface DeltaEntry {
  kind: "delta";
  fromGeneration: bigint;
  toGeneration: bigint;
  born: BigInt64Array;
  died: BigInt64Array;
  bytes: number;
}

interface JumpEntry {
  kind: "jump";
  fromGeneration: bigint;
  toGeneration: bigint;
  before: BigInt64Array;
  after: BigInt64Array;
  bytes: number;
}

type TimelineEntry = DeltaEntry | JumpEntry;

export interface TimelineAdapter {
  generation(): bigint;
  applyPatch(alive: BigInt64Array, dead: BigInt64Array): void;
  loadCells(generation: bigint, cells: BigInt64Array): void;
}

export interface RecordResult {
  recorded: boolean;
  discardedFuture: boolean;
  evictedEntries: number;
}

export class Timeline {
  readonly #adapter: TimelineAdapter;
  #entries: TimelineEntry[] = [];
  #position = 0;
  #usedBytes = 0;
  #budgetBytes: number;
  #hasRewindGap = false;

  constructor(adapter: TimelineAdapter, budgetBytes: number) {
    this.#adapter = adapter;
    this.#budgetBytes = positiveInteger(budgetBytes, "history budget");
  }

  clear(): void {
    this.#entries = [];
    this.#position = 0;
    this.#usedBytes = 0;
    this.#hasRewindGap = false;
  }

  setBudget(budgetBytes: number): number {
    this.#budgetBytes = positiveInteger(budgetBytes, "history budget");
    return this.#evictToBudget();
  }

  recordDelta(
    fromGeneration: bigint,
    toGeneration: bigint,
    born: BigInt64Array,
    died: BigInt64Array,
  ): RecordResult {
    const entry: DeltaEntry = {
      kind: "delta",
      fromGeneration,
      toGeneration,
      born: born.slice(),
      died: died.slice(),
      bytes: born.byteLength + died.byteLength + ENTRY_OVERHEAD_BYTES,
    };
    return this.#record(entry);
  }

  recordJump(
    fromGeneration: bigint,
    toGeneration: bigint,
    before: BigInt64Array,
    after: BigInt64Array,
  ): RecordResult {
    const entry: JumpEntry = {
      kind: "jump",
      fromGeneration,
      toGeneration,
      before: before.slice(),
      after: after.slice(),
      bytes: before.byteLength + after.byteLength + ENTRY_OVERHEAD_BYTES,
    };
    return this.#record(entry);
  }

  seek(position: number): void {
    if (!Number.isInteger(position) || position < 0 || position > this.#entries.length) {
      throw new RangeError(`timeline position ${position} is outside retained history`);
    }
    while (this.#position > position) {
      const entry = this.#entries[this.#position - 1];
      if (!entry) throw new Error("timeline invariant violated while seeking backward");
      this.#applyBackward(entry);
      this.#position -= 1;
    }
    while (this.#position < position) {
      const entry = this.#entries[this.#position];
      if (!entry) throw new Error("timeline invariant violated while seeking forward");
      this.#applyForward(entry);
      this.#position += 1;
    }
  }

  summary(): TimelineSummary {
    const earliest = this.#entries[0]?.fromGeneration ?? this.#adapter.generation();
    const latest = this.#entries.at(-1)?.toGeneration ?? this.#adapter.generation();
    return {
      position: this.#position,
      length: this.#entries.length,
      usedBytes: this.#usedBytes,
      budgetBytes: this.#budgetBytes,
      earliestGeneration: earliest,
      latestGeneration: latest,
      discontinuities: this.#entries.flatMap((entry, index) =>
        entry.kind === "jump" ? [index + 1] : [],
      ),
      hasRewindGap: this.#hasRewindGap,
    };
  }

  #record(entry: TimelineEntry): RecordResult {
    const discardedFuture = this.#position < this.#entries.length;
    if (discardedFuture) {
      const discarded = this.#entries.splice(this.#position);
      this.#usedBytes -= discarded.reduce((sum, value) => sum + value.bytes, 0);
    }

    if (entry.bytes > this.#budgetBytes) {
      this.#entries = [];
      this.#position = 0;
      this.#usedBytes = 0;
      this.#hasRewindGap = true;
      return { recorded: false, discardedFuture, evictedEntries: 0 };
    }

    this.#entries.push(entry);
    this.#position = this.#entries.length;
    this.#usedBytes += entry.bytes;
    const evictedEntries = this.#evictToBudget();
    return { recorded: true, discardedFuture, evictedEntries };
  }

  #evictToBudget(): number {
    let evicted = 0;
    while (this.#usedBytes > this.#budgetBytes && this.#entries.length > 0) {
      const entry = this.#entries.shift();
      if (!entry) break;
      this.#usedBytes -= entry.bytes;
      this.#position = Math.max(0, this.#position - 1);
      this.#hasRewindGap = true;
      evicted += 1;
    }
    return evicted;
  }

  #applyForward(entry: TimelineEntry): void {
    if (entry.kind === "delta") {
      this.#adapter.applyPatch(entry.born.slice(), entry.died.slice());
      if (entry.fromGeneration !== entry.toGeneration) {
        const cells = this.#snapshotFromAdapter();
        this.#adapter.loadCells(entry.toGeneration, cells);
      }
    } else {
      this.#adapter.loadCells(entry.toGeneration, entry.after.slice());
    }
  }

  #applyBackward(entry: TimelineEntry): void {
    if (entry.kind === "delta") {
      this.#adapter.applyPatch(entry.died.slice(), entry.born.slice());
      if (entry.fromGeneration !== entry.toGeneration) {
        const cells = this.#snapshotFromAdapter();
        this.#adapter.loadCells(entry.fromGeneration, cells);
      }
    } else {
      this.#adapter.loadCells(entry.fromGeneration, entry.before.slice());
    }
  }

  #snapshotFromAdapter(): BigInt64Array {
    const candidate = this.#adapter as TimelineAdapter & { liveCells?: () => BigInt64Array };
    if (!candidate.liveCells) {
      throw new Error("timeline adapter must expose liveCells to reverse generation deltas");
    }
    return candidate.liveCells();
  }
}

function positiveInteger(value: number, label: string): number {
  if (!Number.isSafeInteger(value) || value <= 0) {
    throw new RangeError(`${label} must be a positive safe integer`);
  }
  return value;
}
