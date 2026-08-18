/// <reference lib="webworker" />

import init, { StudioEngine } from "../wasm/life_wasm.js";
import {
  PROTOCOL_VERSION,
  type Envelope,
  type WorkerCommand,
  type WorkerEvent,
} from "./protocol.js";
import { Timeline } from "./timeline.js";

const MIB = 1024 * 1024;
const FRAME_INTERVAL_MS = 1000 / 30;
const MAX_STEPS_PER_TURN = 32;

const scope = self as DedicatedWorkerGlobalScope;
let engine: StudioEngine | undefined;
let timeline: Timeline | undefined;
let sessionId = "";
let latestRequestId = 0;
let wasmUrl = "";
let playing = false;
let selectedRate: number | "max" = 12;
let playTimer: number | undefined;
let lastFrameAt = 0;
let rateWindowStartedAt = 0;
let rateWindowSteps = 0;
let achievedRate = 0;
let lastBorn: BigInt64Array<ArrayBufferLike> = new BigInt64Array();
let lastDied: BigInt64Array<ArrayBufferLike> = new BigInt64Array();
let jumpWorker: Worker | undefined;
let jumpStartedAt = 0;
let jumpBefore: BigInt64Array | undefined;
let jumpFrom = 0n;

scope.onmessage = (event: MessageEvent<WorkerCommand>) => {
  void handleCommand(event.data);
};

async function handleCommand(command: WorkerCommand): Promise<void> {
  if (command.protocol !== PROTOCOL_VERSION) return;
  if (command.type !== "initialize" && command.sessionId !== sessionId) return;
  latestRequestId = command.requestId;

  try {
    switch (command.type) {
      case "initialize":
        await initialize(command);
        break;
      case "play":
        requireReady();
        selectedRate = normalizeRate(command.generationsPerSecond);
        startPlaying();
        break;
      case "pause":
        stopPlaying();
        emitPlayback();
        break;
      case "step":
        requireReady();
        stopPlaying();
        for (let index = 0; index < normalizeStepCount(command.count); index += 1) stepOnce();
        emitFrame(true);
        emitPlayback();
        break;
      case "jump":
        requireReady();
        await beginJump(command.targetGeneration);
        break;
      case "cancel-jump":
        cancelJump();
        break;
      case "seek":
        requireReady();
        stopPlaying();
        timeline?.seek(command.position);
        lastBorn = new BigInt64Array();
        lastDied = new BigInt64Array();
        emitFrame(true);
        emitPlayback();
        break;
      case "new-world":
        replaceWorld(() => requireReady().loadCells(0n, command.cells));
        break;
      case "load-document":
        requireReady().loadDocument(command.generation, command.seed, command.cells);
        timeline?.clear();
        clearEffects();
        emitFrame(true);
        break;
      case "new-world-rle":
        replaceWorld(() => requireReady().loadRle(command.source, command.name));
        break;
      case "import-rle-stamp":
        importRleStamp(command);
        emitFrame(true);
        break;
      case "apply-patch":
        stopPlaying();
        applyPatch(command.alive, command.dead);
        emitFrame(true);
        emitPlayback();
        break;
      case "random-fill":
        stopPlaying();
        applyRandomFill(command);
        emitFrame(true);
        emitPlayback();
        break;
      case "reset":
        stopPlaying();
        requireReady().reset();
        timeline?.clear();
        clearEffects();
        emitFrame(true);
        emitPlayback();
        break;
      case "set-current-as-seed":
        stopPlaying();
        requireReady().setCurrentAsSeed();
        timeline?.clear();
        clearEffects();
        emitFrame(true);
        break;
      case "set-history-budget": {
        const evicted = timeline?.setBudget(command.historyBudgetMiB * MIB) ?? 0;
        if (evicted > 0) warn("history-evicted", `${evicted} old timeline entries were evicted.`);
        emitFrame(true);
        break;
      }
      case "export-rle":
        post({ ...envelope(), type: "export-ready", rle: requireReady().exportRle(command.name) });
        break;
      case "request-snapshot": {
        const value = requireReady();
        const seed = value.seedCells();
        const cells = value.liveCells();
        post(
          { ...envelope(), type: "snapshot-ready", generation: value.generation(), seed, cells },
          [seed.buffer, cells.buffer],
        );
        break;
      }
      case "request-frame":
        emitFrame(true);
        break;
    }
  } catch (error) {
    fail("command-failed", errorMessage(error), true);
  }
}

function replaceWorld(load: () => void): void {
  stopPlaying();
  cancelJump(false);
  load();
  timeline?.clear();
  clearEffects();
  emitFrame(true);
  emitPlayback();
}

async function initialize(command: Extract<WorkerCommand, { type: "initialize" }>): Promise<void> {
  stopPlaying();
  cancelJump(false);
  sessionId = command.sessionId;
  wasmUrl = command.wasmUrl;
  await init({ module_or_path: wasmUrl });
  engine?.free();
  engine = new StudioEngine();
  timeline = new Timeline(engine, command.historyBudgetMiB * MIB);
  clearEffects();
  post({ ...envelope(), type: "ready" });
  emitFrame(true);
  emitPlayback();
}

function startPlaying(): void {
  if (playing) return;
  playing = true;
  rateWindowStartedAt = performance.now();
  rateWindowSteps = 0;
  schedulePlayTurn(0);
  emitPlayback();
}

function stopPlaying(): void {
  playing = false;
  if (playTimer !== undefined) scope.clearTimeout(playTimer);
  playTimer = undefined;
}

function schedulePlayTurn(delay: number): void {
  playTimer = scope.setTimeout(playTurn, delay);
}

function playTurn(): void {
  if (!playing) return;
  const turnStarted = performance.now();
  const wanted = selectedRate === "max" ? MAX_STEPS_PER_TURN : Math.max(1, Math.ceil(selectedRate / 30));
  const steps = Math.min(MAX_STEPS_PER_TURN, wanted);
  try {
    for (let index = 0; index < steps; index += 1) stepOnce();
  } catch (error) {
    stopPlaying();
    fail("playback-failed", errorMessage(error), true);
    emitPlayback();
    return;
  }

  rateWindowSteps += steps;
  const now = performance.now();
  if (now - lastFrameAt >= FRAME_INTERVAL_MS) emitFrame(false);
  if (now - rateWindowStartedAt >= 500) {
    achievedRate = (rateWindowSteps * 1000) / (now - rateWindowStartedAt);
    rateWindowStartedAt = now;
    rateWindowSteps = 0;
    emitPlayback();
  }

  const targetDelay = selectedRate === "max" ? 0 : (steps * 1000) / selectedRate;
  schedulePlayTurn(Math.max(0, targetDelay - (performance.now() - turnStarted)));
}

function stepOnce(): void {
  const value = requireReady();
  const from = value.generation();
  value.step();
  const born = value.bornCells();
  const died = value.diedCells();
  const result = timeline?.recordDelta(from, value.generation(), born, died);
  if (result && !result.recorded) {
    warn("history-gap", "This transition exceeded the history budget and cannot be rewound.");
  }
  lastBorn = born;
  lastDied = died;
}

function applyPatch(alive: BigInt64Array, dead: BigInt64Array): void {
  const value = requireReady();
  const generation = value.generation();
  value.applyPatch(alive, dead);
  recordLastDelta(generation);
}

function applyRandomFill(command: Extract<WorkerCommand, { type: "random-fill" }>): void {
  const value = requireReady();
  const generation = value.generation();
  const { minX, minY, maxX, maxY } = command.bounds;
  value.randomFill(minX, minY, maxX, maxY, command.densityPpm, command.seed);
  recordLastDelta(generation);
}

function importRleStamp(command: Extract<WorkerCommand, { type: "import-rle-stamp" }>): void {
  const temporary = StudioEngine.blank();
  try {
    temporary.loadRle(command.source, command.name);
    const source = temporary.liveCells();
    if (source.length === 0) return;
    let minX = source[0] ?? 0n;
    let minY = source[1] ?? 0n;
    for (let index = 2; index < source.length; index += 2) {
      const x = source[index] ?? 0n;
      const y = source[index + 1] ?? 0n;
      if (x < minX) minX = x;
      if (y < minY) minY = y;
    }
    const translated = new BigInt64Array(source.length);
    for (let index = 0; index < source.length; index += 2) {
      translated[index] = (source[index] ?? 0n) - minX + command.targetX;
      translated[index + 1] = (source[index + 1] ?? 0n) - minY + command.targetY;
    }
    applyPatch(translated, new BigInt64Array());
  } finally {
    temporary.free();
  }
}

function recordLastDelta(fromGeneration: bigint): void {
  const value = requireReady();
  const born = value.bornCells();
  const died = value.diedCells();
  const result = timeline?.recordDelta(fromGeneration, value.generation(), born, died);
  if (result && !result.recorded) {
    warn("history-gap", "This edit exceeded the history budget and cannot be undone.");
  }
  lastBorn = born;
  lastDied = died;
}

async function beginJump(targetGeneration: bigint): Promise<void> {
  const value = requireReady();
  stopPlaying();
  if (jumpWorker) throw new Error("a generation jump is already running");
  const current = value.generation();
  if (targetGeneration < current) {
    throw new RangeError("backward jumps are available only through the retained timeline");
  }
  const generations = targetGeneration - current;
  if (generations < 64n) {
    for (let index = 0n; index < generations; index += 1n) stepOnce();
    emitFrame(true);
    return;
  }

  jumpBefore = value.liveCells();
  jumpFrom = current;
  jumpStartedAt = performance.now();
  const worker = new Worker(new URL("./jump-worker.js", import.meta.url), { type: "module" });
  jumpWorker = worker;
  worker.onmessage = (event: MessageEvent<JumpWorkerResponse>) => finishJump(event.data);
  worker.onerror = (event) => {
    fail("jump-worker-failed", event.message || "Hashlife jump worker failed", true);
    cancelJump(false);
  };
  const cells = jumpBefore.slice();
  worker.postMessage({ wasmUrl, generation: current, generations, cells }, [cells.buffer]);
  post({
    ...envelope(),
    type: "jump-started",
    fromGeneration: current,
    targetGeneration,
  });
  emitPlayback();
}

function finishJump(response: JumpWorkerResponse): void {
  const worker = jumpWorker;
  jumpWorker = undefined;
  worker?.terminate();
  if (!response.ok) {
    jumpBefore = undefined;
    fail("jump-failed", response.message, true);
    return;
  }
  const before = jumpBefore;
  jumpBefore = undefined;
  if (!before) {
    fail("jump-state-lost", "The pre-jump checkpoint was unavailable.", true);
    return;
  }
  requireReady().loadCells(response.generation, response.cells);
  const result = timeline?.recordJump(jumpFrom, response.generation, before, response.cells);
  if (result && !result.recorded) {
    warn("history-gap", "The jump checkpoint exceeded the history budget.");
  }
  clearEffects();
  post({
    ...envelope(),
    type: "jump-finished",
    generation: response.generation,
    elapsedMs: performance.now() - jumpStartedAt,
  });
  emitFrame(true);
}

function cancelJump(emit = true): void {
  if (!jumpWorker) return;
  jumpWorker.terminate();
  jumpWorker = undefined;
  jumpBefore = undefined;
  if (emit) post({ ...envelope(), type: "jump-cancelled" });
}

function emitFrame(force: boolean): void {
  if (!engine || !timeline) return;
  const now = performance.now();
  if (!force && now - lastFrameAt < FRAME_INTERVAL_MS) return;
  lastFrameAt = now;
  const cells = engine.liveCells();
  const born = lastBorn.slice();
  const died = lastDied.slice();
  const event: WorkerEvent = {
    ...envelope(),
    type: "frame",
    generation: engine.generation(),
    population: engine.population(),
    cells,
    born,
    died,
    timeline: timeline.summary(),
  };
  post(event, [cells.buffer, born.buffer, died.buffer]);
}

function emitPlayback(): void {
  post({
    ...envelope(),
    type: "playback",
    playing,
    selectedRate,
    achievedRate,
  });
}

function clearEffects(): void {
  lastBorn = new BigInt64Array();
  lastDied = new BigInt64Array();
}

function requireReady(): StudioEngine {
  if (!engine) throw new Error("simulation worker has not been initialized");
  return engine;
}

function envelope(): Envelope {
  return { protocol: PROTOCOL_VERSION, sessionId, requestId: latestRequestId };
}

function post(event: WorkerEvent, transfer: Transferable[] = []): void {
  scope.postMessage(event, transfer);
}

function warn(code: string, message: string): void {
  post({ ...envelope(), type: "warning", code, message });
}

function fail(code: string, message: string, recoverable: boolean): void {
  post({ ...envelope(), type: "error", code, message, recoverable });
}

function normalizeRate(rate: number | "max"): number | "max" {
  if (rate === "max") return rate;
  if (!Number.isFinite(rate) || rate < 1 || rate > 240) {
    throw new RangeError("playback speed must be between 1 and 240 generations per second");
  }
  return rate;
}

function normalizeStepCount(count: number): number {
  if (!Number.isSafeInteger(count) || count < 1 || count > 63) {
    throw new RangeError("step count must be an integer between 1 and 63");
  }
  return count;
}

function errorMessage(error: unknown): string {
  return error instanceof Error ? error.message : String(error);
}

type JumpWorkerResponse =
  | { ok: true; generation: bigint; cells: BigInt64Array }
  | { ok: false; message: string };
