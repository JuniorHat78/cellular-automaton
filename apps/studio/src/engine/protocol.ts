export const PROTOCOL_VERSION = 1 as const;
export const HISTORY_BUDGETS_MIB = [32, 64, 128, 256, 512] as const;
export type HistoryBudgetMiB = (typeof HISTORY_BUDGETS_MIB)[number];

export interface Envelope {
  protocol: typeof PROTOCOL_VERSION;
  sessionId: string;
  requestId: number;
}

export type WorkerCommand =
  | (Envelope & { type: "initialize"; wasmUrl: string; historyBudgetMiB: HistoryBudgetMiB })
  | (Envelope & { type: "play"; generationsPerSecond: number | "max" })
  | (Envelope & { type: "pause" })
  | (Envelope & { type: "step"; count: number })
  | (Envelope & { type: "jump"; targetGeneration: bigint })
  | (Envelope & { type: "cancel-jump" })
  | (Envelope & { type: "seek"; position: number })
  | (Envelope & { type: "new-world"; cells: BigInt64Array })
  | (Envelope & {
      type: "load-document";
      generation: bigint;
      seed: BigInt64Array;
      cells: BigInt64Array;
    })
  | (Envelope & { type: "new-world-rle"; source: string; name: string })
  | (Envelope & {
      type: "import-rle-stamp";
      source: string;
      name: string;
      targetX: bigint;
      targetY: bigint;
    })
  | (Envelope & { type: "apply-patch"; alive: BigInt64Array; dead: BigInt64Array })
  | (Envelope & {
      type: "random-fill";
      bounds: CellBounds;
      densityPpm: number;
      seed: bigint;
    })
  | (Envelope & { type: "reset" })
  | (Envelope & { type: "set-current-as-seed" })
  | (Envelope & { type: "set-history-budget"; historyBudgetMiB: HistoryBudgetMiB })
  | (Envelope & { type: "export-rle"; name: string })
  | (Envelope & { type: "request-snapshot" })
  | (Envelope & { type: "request-frame" });

export interface CellBounds {
  minX: bigint;
  minY: bigint;
  maxX: bigint;
  maxY: bigint;
}

export interface TimelineSummary {
  position: number;
  length: number;
  usedBytes: number;
  budgetBytes: number;
  earliestGeneration: bigint;
  latestGeneration: bigint;
  discontinuities: number[];
  hasRewindGap: boolean;
}

export type WorkerEvent =
  | (Envelope & { type: "ready" })
  | (Envelope & {
      type: "frame";
      generation: bigint;
      population: number;
      cells: BigInt64Array;
      born: BigInt64Array;
      died: BigInt64Array;
      timeline: TimelineSummary;
    })
  | (Envelope & {
      type: "playback";
      playing: boolean;
      selectedRate: number | "max";
      achievedRate: number;
    })
  | (Envelope & { type: "jump-started"; fromGeneration: bigint; targetGeneration: bigint })
  | (Envelope & { type: "jump-finished"; generation: bigint; elapsedMs: number })
  | (Envelope & { type: "jump-cancelled" })
  | (Envelope & { type: "export-ready"; rle: string })
  | (Envelope & {
      type: "snapshot-ready";
      generation: bigint;
      seed: BigInt64Array;
      cells: BigInt64Array;
    })
  | (Envelope & { type: "warning"; code: string; message: string })
  | (Envelope & { type: "error"; code: string; message: string; recoverable: boolean });

export function isWorkerEvent(value: unknown): value is WorkerEvent {
  if (typeof value !== "object" || value === null) return false;
  const candidate = value as Partial<WorkerEvent>;
  return (
    candidate.protocol === PROTOCOL_VERSION &&
    typeof candidate.sessionId === "string" &&
    typeof candidate.requestId === "number" &&
    typeof candidate.type === "string"
  );
}

export function makeEnvelope(sessionId: string, requestId: number): Envelope {
  return { protocol: PROTOCOL_VERSION, sessionId, requestId };
}

export function transferablesForCommand(command: WorkerCommand): ArrayBuffer[] {
  switch (command.type) {
    case "new-world":
      return [transferableBuffer(command.cells)];
    case "load-document":
      return [transferableBuffer(command.seed), transferableBuffer(command.cells)];
    case "apply-patch":
      return [transferableBuffer(command.alive), transferableBuffer(command.dead)];
    default:
      return [];
  }
}

function transferableBuffer(view: BigInt64Array): ArrayBuffer {
  if (!(view.buffer instanceof ArrayBuffer)) {
    throw new TypeError("shared coordinate buffers cannot be transferred");
  }
  return view.buffer;
}
