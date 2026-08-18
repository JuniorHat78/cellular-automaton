import { EngineClient, workerEvent } from "./engine/client.js";
import {
  HISTORY_BUDGETS_MIB,
  type CellBounds,
  type HistoryBudgetMiB,
  type TimelineSummary,
  type WorkerEvent,
} from "./engine/protocol.js";
import { Camera } from "./render/camera.js";
import { CanvasRenderer } from "./render/canvas-renderer.js";
import type { Renderer, SimulationFrame, VisualSettings } from "./render/renderer.js";
import { WebGpuRenderer } from "./render/webgpu-renderer.js";
import { loadDocument, saveDocument, type StudioDocumentV1 } from "./storage/document.js";

type Tool = "pencil" | "eraser" | "select" | "stamp" | "random";
type Point = readonly [bigint, bigint];
type Selection = CellBounds;

interface LifePattern {
  id: string;
  name: string;
  category: string;
  description: string;
  cells?: readonly Point[];
  rle?: string;
}

const GLIDER: readonly Point[] = [[1n, 0n], [2n, 1n], [0n, 2n], [1n, 2n], [2n, 2n]];
const LWSS: readonly Point[] = [[1n, 0n], [2n, 0n], [3n, 0n], [4n, 0n], [0n, 1n], [4n, 1n], [4n, 2n], [0n, 3n], [3n, 3n]];
const R_PENTOMINO: readonly Point[] = [[1n, 0n], [2n, 0n], [0n, 1n], [1n, 1n], [1n, 2n]];
const ACORN: readonly Point[] = [[1n, 0n], [3n, 1n], [0n, 2n], [1n, 2n], [4n, 2n], [5n, 2n], [6n, 2n]];
const BLINKER: readonly Point[] = [[0n, 0n], [1n, 0n], [2n, 0n]];
const TOAD: readonly Point[] = [[1n, 0n], [2n, 0n], [3n, 0n], [0n, 1n], [1n, 1n], [2n, 1n]];

const LIFE_SAMPLER_RLE = `#N life-sampler
#P -38 -17
x = 67, y = 32, rule = B3/S23
bo$2bo$3o2$5bo$6bo$4b3o2$9bo$10bo52b3o$8b3o$34b3o3b3o2$32bo4bobo4bo$32bo4bobo4bo$32bo4bobo4bo$34b3o3b3o2$34b3o3b3o$32bo4bobo4bo18b3o$32bo4bobo4bo17b3o$32bo4bobo4bo2$34b3o3b3o6$64b2o$63bo2bo$64b2o!`;
const GOSPER_RLE = `#N gosper-glider-gun
x = 36, y = 9, rule = B3/S23
24bo$22bobo$12b2o6b2o12b2o$11bo3bo4b2o12b2o$2o8bo5bo3b2o$2o8bo3bob2o4bobo$10bo5bo7bo$11bo3bo$12b2o!`;
const PULSAR_RLE = `#N pulsar
x = 13, y = 13, rule = B3/S23
2b3o3b3o$13b$o4bobo4bo$o4bobo4bo$o4bobo4bo$2b3o3b3o$13b$2b3o3b3o$o4bobo4bo$o4bobo4bo$o4bobo4bo$13b$2b3o3b3o!`;
const DIEHARD_RLE = `#N diehard
x = 8, y = 3, rule = B3/S23
6bo$2o$bo3b3o!`;
const PENTADECATHLON_RLE = `#N pentadecathlon
x = 10, y = 3, rule = B3/S23
2bo4bo$2ob4ob2o$2bo4bo!`;

const STAMP_PATTERNS: LifePattern[] = [
  { id: "glider", name: "Glider", category: "Spaceship", description: "A five-cell diagonal traveller.", cells: GLIDER },
  { id: "lwss", name: "LWSS", category: "Spaceship", description: "A compact horizontal spaceship.", cells: LWSS },
  { id: "r-pentomino", name: "R-pentomino", category: "Methuselah", description: "Small beginning, long evolution.", cells: R_PENTOMINO },
  { id: "acorn", name: "Acorn", category: "Methuselah", description: "Seven cells with a long lifespan.", cells: ACORN },
  { id: "blinker", name: "Blinker", category: "Oscillator", description: "The smallest oscillator.", cells: BLINKER },
  { id: "toad", name: "Toad", category: "Oscillator", description: "A period-two oscillator.", cells: TOAD },
];

const WORLD_PATTERNS: LifePattern[] = [
  { id: "blank", name: "Blank canvas", category: "Empty", description: "Start clean and draw every cell yourself.", cells: [] },
  { id: "sampler", name: "Life sampler", category: "Collection", description: "A balanced field of travellers and oscillators.", rle: LIFE_SAMPLER_RLE },
  { id: "glider", name: "Glider", category: "Spaceship", description: "The iconic five-cell diagonal traveller.", cells: GLIDER },
  { id: "acorn", name: "Acorn", category: "Methuselah", description: "Seven cells that take 5,206 generations to settle.", cells: ACORN },
  { id: "r-pentomino", name: "R-pentomino", category: "Methuselah", description: "Five cells, more than a thousand generations of chaos.", cells: R_PENTOMINO },
  { id: "gosper", name: "Gosper glider gun", category: "Gun", description: "A landmark machine that emits gliders forever.", rle: GOSPER_RLE },
  { id: "pulsar", name: "Pulsar", category: "Oscillator", description: "A beautifully symmetric period-three oscillator.", rle: PULSAR_RLE },
  { id: "diehard", name: "Diehard", category: "Methuselah", description: "Seven cells that disappear after 130 generations.", rle: DIEHARD_RLE },
  { id: "pentadecathlon", name: "Pentadecathlon", category: "Oscillator", description: "A compact oscillator with period fifteen.", rle: PENTADECATHLON_RLE },
];

const elements = {
  studio: required<HTMLElement>(".studio"),
  world: required<HTMLElement>("#world"),
  canvas: required<HTMLCanvasElement>("#canvas"),
  newWorld: required<HTMLButtonElement>("#new-world"),
  restart: required<HTMLButtonElement>("#restart"),
  play: required<HTMLButtonElement>("#play"),
  step: required<HTMLButtonElement>("#step"),
  generation: required<HTMLInputElement>("#generation"),
  speed: required<HTMLSelectElement>("#speed"),
  population: required<HTMLElement>("#population"),
  achievedRate: required<HTMLElement>("#achieved-rate"),
  rendererStatus: required<HTMLButtonElement>("#renderer-status"),
  worldName: required<HTMLElement>("#world-name"),
  openSettings: required<HTMLButtonElement>("#open-settings"),
  inspector: required<HTMLElement>("#inspector"),
  inspectorTitle: required<HTMLElement>("#inspector-title"),
  stampOptions: required<HTMLElement>("#stamp-options"),
  patterns: required<HTMLElement>("#patterns"),
  patternName: required<HTMLElement>("#pattern-name"),
  randomOptions: required<HTMLElement>("#random-options"),
  density: required<HTMLInputElement>("#density"),
  densityOutput: required<HTMLOutputElement>("#density-output"),
  randomSeed: required<HTMLInputElement>("#random-seed"),
  applyRandom: required<HTMLButtonElement>("#apply-random"),
  timeline: required<HTMLInputElement>("#timeline"),
  timelineGeneration: required<HTMLElement>("#timeline-generation"),
  timelineRange: required<HTMLElement>("#timeline-range"),
  memoryFill: required<HTMLElement>("#memory-fill"),
  memoryLabel: required<HTMLElement>("#memory-label"),
  historyBudget: required<HTMLSelectElement>("#history-budget"),
  selection: required<HTMLElement>("#selection"),
  selectionLabel: required<HTMLElement>("#selection .selection-label"),
  brushHalo: required<HTMLElement>("#brush-halo"),
  coordinates: required<HTMLElement>("#coordinates"),
  firstRunHint: required<HTMLElement>("#first-run-hint"),
  emptyState: required<HTMLElement>("#empty-state"),
  emptyChoose: required<HTMLButtonElement>("#empty-choose"),
  emptyDraw: required<HTMLButtonElement>("#empty-draw"),
  newWorldDialog: required<HTMLDialogElement>("#new-world-dialog"),
  closeNewWorld: required<HTMLButtonElement>("#close-new-world"),
  worldPatterns: required<HTMLElement>("#world-patterns"),
  importNewWorld: required<HTMLButtonElement>("#import-new-world"),
  jumpOverlay: required<HTMLElement>("#jump-overlay"),
  jumpLabel: required<HTMLElement>("#jump-label"),
  cancelJump: required<HTMLButtonElement>("#cancel-jump"),
  toasts: required<HTMLElement>("#toasts"),
  announcer: required<HTMLElement>("#announcer"),
  saveState: required<HTMLElement>("#save-state"),
  fileInput: required<HTMLInputElement>("#file-input"),
  stampFileInput: required<HTMLInputElement>("#stamp-file-input"),
  visualGrid: required<HTMLInputElement>("#visual-grid"),
  visualGlow: required<HTMLInputElement>("#visual-glow"),
  visualBirths: required<HTMLInputElement>("#visual-births"),
  visualTrails: required<HTMLInputElement>("#visual-trails"),
};

const camera = new Camera();
const systemReducedMotion = matchMedia("(prefers-reduced-motion: reduce)");
let visuals: VisualSettings = {
  grid: true,
  glow: true,
  births: true,
  trails: true,
  reducedMotion: systemReducedMotion.matches,
};
let historyBudgetMiB: HistoryBudgetMiB = 128;
let playbackRate: number | "max" = 12;
let randomSeed = 42n;
let renderer: Renderer | undefined;
let frame: SimulationFrame | undefined;
let timeline: TimelineSummary | undefined;
let playing = false;
let selectedTool: Tool = "pencil";
let selectedPattern = STAMP_PATTERNS[0] as LifePattern;
let selection: Selection | undefined;
let worldName = "Life sampler";
let lifecycleRequestId: number | undefined;
let pendingWorldName: string | undefined;
let lifecycleAction: "initialize" | "new" | "restart" | "seed" | undefined;
let frameOnNextUpdate = true;
let renderQueued = false;
let initialRestoreComplete = false;
let saveTimer: number | undefined;
let jumpTimer: number | undefined;
let jumpStartedAt = 0;
let pointerOperation: PointerOperation | undefined;

const client = new EngineClient(historyBudgetMiB);
client.addEventListener("event", (event) => handleWorkerEvent(workerEvent(event)));

void start();
startHeartbeat();

async function start(): Promise<void> {
  buildPatternShelf();
  buildWorldChooser();
  bindControls();
  bindCanvas();
  selectTool("pencil");
  await initializeRenderer();

  let saved: StudioDocumentV1 | undefined;
  try {
    saved = await loadDocument();
  } catch (error) {
    toast(message(error), "warning");
  }

  await client.ready();
  if (saved) {
    restorePreferences(saved);
    worldName = saved.worldName?.trim() || "Saved world";
    updateWorldIdentity();
    client.send({
      type: "load-document",
      generation: saved.generation,
      seed: saved.seed.slice(),
      cells: saved.cells.slice(),
    });
    camera.restore(saved.camera);
    frameOnNextUpdate = false;
  } else {
    beginNewWorld(WORLD_PATTERNS[1] as LifePattern, "initialize");
  }
  initialRestoreComplete = true;
  scheduleSave();
  requestRender();
}

function handleWorkerEvent(event: WorkerEvent): void {
  switch (event.type) {
    case "frame":
      frame = {
        generation: event.generation,
        population: event.population,
        cells: event.cells,
        born: event.born,
        died: event.died,
        receivedAt: performance.now(),
      };
      timeline = event.timeline;
      if (frameOnNextUpdate) {
        camera.frame(event.cells, elements.world.clientWidth, elements.world.clientHeight);
        frameOnNextUpdate = false;
      }
      updateReadouts(event.timeline);
      elements.emptyState.hidden = event.population !== 0;
      if (event.requestId === lifecycleRequestId) completeLifecycle();
      updateSelectionOverlay();
      requestRender();
      scheduleSave();
      break;
    case "playback":
      playing = event.playing;
      elements.play.dataset.active = String(playing);
      elements.play.setAttribute("aria-label", playing ? "Pause simulation" : "Play simulation");
      elements.achievedRate.textContent = `${formatRate(event.achievedRate)} gen/s`;
      break;
    case "jump-started":
      jumpStartedAt = performance.now();
      elements.jumpOverlay.hidden = false;
      updateJumpLabel(event.targetGeneration);
      jumpTimer = window.setInterval(() => updateJumpLabel(event.targetGeneration), 500);
      break;
    case "jump-finished":
      closeJumpOverlay();
      announce(`Jump finished at generation ${event.generation.toLocaleString()}`);
      toast(`Jumped to generation ${event.generation.toLocaleString()} in ${(event.elapsedMs / 1000).toFixed(2)}s.`);
      break;
    case "jump-cancelled":
      closeJumpOverlay();
      restoreGenerationInput();
      toast("Generation jump cancelled. The committed world was preserved.");
      break;
    case "export-ready":
      downloadRle(event.rle);
      break;
    case "snapshot-ready":
      void persistSnapshot(event.generation, event.seed, event.cells);
      break;
    case "warning":
      toast(event.message, "warning");
      break;
    case "error":
      closeJumpOverlay();
      if (event.requestId === lifecycleRequestId) cancelLifecycle();
      restoreGenerationInput();
      toast(event.message, "warning");
      announce(`Error: ${event.message}`);
      break;
    case "ready":
      break;
  }
}

async function initializeRenderer(forceWebGpu = false): Promise<void> {
  renderer?.destroy();
  renderer = undefined;
  const forceCanvas = new URLSearchParams(location.search).get("renderer") === "canvas" && !forceWebGpu;
  if (!forceCanvas) {
    try {
      renderer = await WebGpuRenderer.create(elements.canvas, {
        onDeviceLost: () => void fallBackToCanvas("WebGPU device was lost; Canvas 2D is active."),
        onWarning: (value) => toast(value, "warning"),
      });
      setRendererStatus("WebGPU", "ready");
      requestRender();
      return;
    } catch (error) {
      toast(`${message(error)} Using Canvas 2D.`, "warning");
    }
  }
  renderer = new CanvasRenderer(elements.canvas);
  setRendererStatus("Canvas 2D", "fallback");
  requestRender();
}

async function fallBackToCanvas(reason: string): Promise<void> {
  toast(reason, "warning");
  renderer = new CanvasRenderer(elements.canvas);
  setRendererStatus("Canvas 2D", "fallback");
  requestRender();
}

function requestRender(): void {
  if (renderQueued) return;
  renderQueued = true;
  requestAnimationFrame(renderFrame);
}

function renderFrame(): void {
  renderQueued = false;
  if (!renderer || !frame) return;
  try {
    renderer.render(frame, camera, visuals);
  } catch (error) {
    if (renderer.kind === "webgpu") void fallBackToCanvas(`WebGPU render failed: ${message(error)}`);
    else toast(`Render failed: ${message(error)}`, "warning");
  }
  if (!visuals.reducedMotion && performance.now() - frame.receivedAt < 210 && (visuals.births || visuals.trails)) {
    requestRender();
  }
}

function bindControls(): void {
  elements.newWorld.addEventListener("click", openNewWorldChooser);
  elements.restart.addEventListener("click", restartWorld);
  elements.play.addEventListener("click", togglePlay);
  elements.step.addEventListener("click", () => {
    dismissHint();
    client.send({ type: "step", count: 1 });
  });
  elements.speed.addEventListener("change", () => {
    playbackRate = elements.speed.value === "max" ? "max" : Number(elements.speed.value);
    if (playing) client.send({ type: "play", generationsPerSecond: playbackRate });
    scheduleSave();
  });
  elements.generation.addEventListener("change", jumpFromInput);
  elements.generation.addEventListener("keydown", (event) => {
    if (event.key === "Enter") {
      event.preventDefault();
      elements.generation.blur();
    }
  });
  elements.cancelJump.addEventListener("click", () => client.send({ type: "cancel-jump" }));
  elements.timeline.addEventListener("input", () => {
    client.send({ type: "seek", position: Number(elements.timeline.value) });
  });
  elements.rendererStatus.addEventListener("click", () => {
    if (renderer?.kind === "canvas2d") void initializeRenderer(true);
  });
  required<HTMLButtonElement>("#frame-world").addEventListener("click", frameWorld);

  document.querySelectorAll<HTMLButtonElement>("button[data-tool]").forEach((button) => {
    button.addEventListener("click", () => selectTool(button.dataset.tool as Tool));
  });
  elements.applyRandom.addEventListener("click", () => applyRandomFill());
  elements.density.addEventListener("input", () => {
    elements.densityOutput.value = `${elements.density.value}%`;
  });
  elements.historyBudget.addEventListener("change", () => {
    const value = Number(elements.historyBudget.value);
    if (!isHistoryBudget(value)) return;
    historyBudgetMiB = value;
    client.send({ type: "set-history-budget", historyBudgetMiB: value });
    scheduleSave();
  });

  for (const [checkbox, key] of [
    [elements.visualGrid, "grid"],
    [elements.visualGlow, "glow"],
    [elements.visualBirths, "births"],
    [elements.visualTrails, "trails"],
  ] as const) {
    checkbox.addEventListener("change", () => {
      visuals = { ...visuals, [key]: checkbox.checked };
      requestRender();
      scheduleSave();
    });
  }
  systemReducedMotion.addEventListener("change", () => {
    visuals = { ...visuals, reducedMotion: systemReducedMotion.matches };
    requestRender();
  });

  required<HTMLButtonElement>("#open-rle").addEventListener("click", () => elements.fileInput.click());
  required<HTMLButtonElement>("#import-stamp").addEventListener("click", () => elements.stampFileInput.click());
  required<HTMLButtonElement>("#export-rle").addEventListener("click", () => client.send({ type: "export-rle", name: "life-studio" }));
  required<HTMLButtonElement>("#set-seed").addEventListener("click", () => {
    beginLifecycle(client.send({ type: "set-current-as-seed" }), "Custom world", "seed");
  });
  required<HTMLButtonElement>("#clear").addEventListener("click", clearWorld);
  elements.fileInput.addEventListener("change", () => void openSelectedFile(false));
  elements.stampFileInput.addEventListener("change", () => void openSelectedFile(true));

  required<HTMLButtonElement>("#toggle-inspector").addEventListener("click", () => {
    closeInspector();
  });
  elements.openSettings.addEventListener("click", () => {
    if (elements.studio.classList.contains("panel-collapsed")) openInspector("Settings");
    else closeInspector();
  });
  elements.emptyChoose.addEventListener("click", openNewWorldChooser);
  elements.emptyDraw.addEventListener("click", () => {
    selectTool("pencil");
    elements.world.focus();
  });
  elements.closeNewWorld.addEventListener("click", () => elements.newWorldDialog.close());
  elements.importNewWorld.addEventListener("click", () => elements.fileInput.click());
  elements.newWorldDialog.addEventListener("click", (event) => {
    if (event.target === elements.newWorldDialog) elements.newWorldDialog.close();
  });

  addEventListener("keydown", handleKeyDown);
  addEventListener("resize", () => {
    renderer?.resize();
    updateSelectionOverlay();
    requestRender();
  });
  document.addEventListener("visibilitychange", () => {
    if (document.visibilityState === "hidden") requestSnapshotSave();
  });
}

function bindCanvas(): void {
  elements.world.addEventListener("pointerdown", onPointerDown);
  elements.world.addEventListener("pointermove", onPointerMove);
  elements.world.addEventListener("pointerup", onPointerUp);
  elements.world.addEventListener("pointercancel", onPointerUp);
  elements.world.addEventListener("pointerleave", () => {
    if (!pointerOperation) elements.brushHalo.hidden = true;
  });
  elements.world.addEventListener("wheel", (event) => {
    event.preventDefault();
    const point = canvasPoint(event);
    camera.zoomAt(point.x, point.y, Math.exp(-event.deltaY * 0.0014), elements.world.clientWidth, elements.world.clientHeight);
    updateSelectionOverlay();
    requestRender();
    scheduleSave();
  }, { passive: false });
  elements.world.addEventListener("contextmenu", (event) => event.preventDefault());
  elements.world.addEventListener("dragover", (event) => {
    event.preventDefault();
    elements.world.classList.add("drop-target");
  });
  elements.world.addEventListener("dragleave", () => elements.world.classList.remove("drop-target"));
  elements.world.addEventListener("drop", (event) => void dropRle(event));
}

function onPointerDown(event: PointerEvent): void {
  if (event.target instanceof Element && event.target.closest("button, input, select, a")) return;
  elements.world.focus({ preventScroll: true });
  elements.world.setPointerCapture(event.pointerId);
  const point = canvasPoint(event);
  const cell = camera.screenToCell(point.x, point.y, elements.world.clientWidth, elements.world.clientHeight);
  if (event.button === 1) {
    pointerOperation = { kind: "pan", lastX: point.x, lastY: point.y };
    elements.canvas.dataset.panning = "true";
    return;
  }

  dismissHint();
  if (selectedTool === "pencil" || selectedTool === "eraser") {
    pointerOperation = { kind: "paint", alive: selectedTool === "pencil", cells: new Map() };
    addPaintCell(cell);
  } else if (selectedTool === "stamp") {
    stampPattern(cell);
  } else if (selectedTool === "random") {
    applyRandomFill(cell);
  } else if (selection && contains(selection, cell)) {
    pointerOperation = { kind: "move-selection", start: cell, copy: event.altKey };
  } else {
    selection = boundsFromPoints(cell, cell);
    pointerOperation = { kind: "select", start: cell };
    elements.world.classList.add("selecting");
    updateSelectionOverlay();
  }
}

function onPointerMove(event: PointerEvent): void {
  const point = canvasPoint(event);
  const cell = camera.screenToCell(point.x, point.y, elements.world.clientWidth, elements.world.clientHeight);
  elements.coordinates.textContent = `${cell[0].toLocaleString()}, ${cell[1].toLocaleString()}`;
  updateBrushHalo(point.x, point.y);
  if (!pointerOperation) return;

  if (pointerOperation.kind === "pan") {
    camera.panByPixels(point.x - pointerOperation.lastX, point.y - pointerOperation.lastY);
    pointerOperation.lastX = point.x;
    pointerOperation.lastY = point.y;
    updateSelectionOverlay();
    requestRender();
  } else if (pointerOperation.kind === "paint") {
    addPaintCell(cell);
  } else if (pointerOperation.kind === "select") {
    selection = boundsFromPoints(pointerOperation.start, cell);
    updateSelectionOverlay();
  } else {
    const dx = cell[0] - pointerOperation.start[0];
    const dy = cell[1] - pointerOperation.start[1];
    elements.selection.style.transform = `translate(${Number(dx) * camera.zoom}px, ${Number(dy) * camera.zoom}px)`;
  }
}

function onPointerUp(event: PointerEvent): void {
  const operation = pointerOperation;
  pointerOperation = undefined;
  delete elements.canvas.dataset.panning;
  elements.world.classList.remove("selecting");
  elements.selection.style.transform = "";
  if (!operation) return;
  const point = canvasPoint(event);
  const cell = camera.screenToCell(point.x, point.y, elements.world.clientWidth, elements.world.clientHeight);
  if (operation.kind === "paint") {
    const values = pointsToArray([...operation.cells.values()]);
    client.send({
      type: "apply-patch",
      alive: operation.alive ? values : new BigInt64Array(),
      dead: operation.alive ? new BigInt64Array() : values,
    });
  } else if (operation.kind === "move-selection" && selection) {
    moveSelection(cell[0] - operation.start[0], cell[1] - operation.start[1], operation.copy);
  } else if (operation.kind === "select") {
    updateSelectionOverlay();
    announce(`Selected ${selectionWidth(selection)} by ${selectionHeight(selection)} cells.`);
  }
}

function addPaintCell(cell: Point): void {
  if (pointerOperation?.kind !== "paint") return;
  pointerOperation.cells.set(pointKey(cell), cell);
}

function moveSelection(dx: bigint, dy: bigint, copy: boolean): void {
  if (!selection || !frame || (dx === 0n && dy === 0n)) return;
  const selected = cellsInside(frame.cells, selection);
  try {
    const moved = selected.map(([x, y]) => checkedPoint(x + dx, y + dy));
    client.send({
      type: "apply-patch",
      alive: pointsToArray(moved),
      dead: copy ? new BigInt64Array() : pointsToArray(selected),
    });
    selection = {
      minX: selection.minX + dx,
      minY: selection.minY + dy,
      maxX: selection.maxX + dx,
      maxY: selection.maxY + dy,
    };
    updateSelectionOverlay();
  } catch (error) {
    toast(message(error), "warning");
  }
}

function deleteSelection(): void {
  if (!selection || !frame) return;
  client.send({ type: "apply-patch", alive: new BigInt64Array(), dead: pointsToArray(cellsInside(frame.cells, selection)) });
}

function stampPattern(target: Point): void {
  const cells = patternCells(selectedPattern).map(([x, y]) => checkedPoint(target[0] + x, target[1] + y));
  client.send({ type: "apply-patch", alive: pointsToArray(cells), dead: new BigInt64Array() });
}

function applyRandomFill(at?: Point): void {
  let bounds = selection ?? camera.visibleBounds(elements.world.clientWidth, elements.world.clientHeight, 0);
  if (at && !selection) bounds = { minX: at[0] - 12n, minY: at[1] - 12n, maxX: at[0] + 12n, maxY: at[1] + 12n };
  try {
    randomSeed = BigInt(elements.randomSeed.value.trim());
  } catch {
    toast("Random seed must be an integer.", "warning");
    return;
  }
  client.send({
    type: "random-fill",
    bounds,
    densityPpm: Number(elements.density.value) * 10_000,
    seed: randomSeed,
  });
}

function clearWorld(): void {
  if (!frame || frame.cells.length === 0) return;
  selection = undefined;
  client.send({ type: "apply-patch", alive: new BigInt64Array(), dead: frame.cells.slice() });
  toast(`Canvas cleared. Restart restores ${worldName}.`);
}

function togglePlay(): void {
  dismissHint();
  client.send(playing ? { type: "pause" } : { type: "play", generationsPerSecond: playbackRate });
}

function jumpFromInput(): void {
  try {
    const targetGeneration = BigInt(elements.generation.value.replaceAll(",", "").trim());
    if (targetGeneration < 0n) throw new RangeError("Generation cannot be negative.");
    client.send({ type: "jump", targetGeneration });
  } catch (error) {
    toast(message(error), "warning");
    restoreGenerationInput();
  }
}

function restoreGenerationInput(): void {
  elements.generation.value = frame?.generation.toString() ?? "0";
}

function frameWorld(): void {
  if (!frame) return;
  camera.frame(frame.cells, elements.world.clientWidth, elements.world.clientHeight);
  updateSelectionOverlay();
  requestRender();
  scheduleSave();
}

function selectTool(tool: Tool): void {
  selectedTool = tool;
  elements.canvas.dataset.tool = tool;
  document.querySelectorAll<HTMLButtonElement>("button[data-tool]").forEach((button) => {
    const active = button.dataset.tool === tool;
    button.classList.toggle("active", active);
    button.setAttribute("aria-pressed", String(active));
  });
  elements.stampOptions.hidden = tool !== "stamp";
  elements.randomOptions.hidden = tool !== "random";
  if (tool === "stamp") openInspector("Stamp");
  else if (tool === "random") openInspector("Random fill");
  elements.world.classList.toggle("selecting", tool === "select");
  if (tool !== "select") selection = undefined;
  updateSelectionOverlay();
}

function handleKeyDown(event: KeyboardEvent): void {
  if (isTypingTarget(event.target)) return;
  if (elements.newWorldDialog.open) return;
  if ((event.ctrlKey || event.metaKey) && event.key.toLowerCase() === "n") {
    event.preventDefault();
    openNewWorldChooser();
    return;
  }
  if (event.code === "Space") {
    if (!event.repeat) togglePlay();
    event.preventDefault();
    return;
  }
  if ((event.ctrlKey || event.metaKey) && event.key.toLowerCase() === "z") {
    if (timeline) client.send({ type: "seek", position: Math.max(0, timeline.position - 1) });
    event.preventDefault();
    return;
  }
  if ((event.ctrlKey || event.metaKey) && event.key.toLowerCase() === "y") {
    if (timeline) client.send({ type: "seek", position: Math.min(timeline.length, timeline.position + 1) });
    event.preventDefault();
    return;
  }
  if (event.shiftKey && event.key.toLowerCase() === "r") {
    restartWorld();
    return;
  }
  if (event.key.toLowerCase() === "n") {
    openNewWorldChooser();
    return;
  }
  const tool = ({ p: "pencil", e: "eraser", s: "select", t: "stamp", r: "random" } as const)[event.key.toLowerCase() as "p"];
  if (tool) selectTool(tool);
  else if (event.key === ".") client.send({ type: "step", count: 1 });
  else if (event.key.toLowerCase() === "f") frameWorld();
  else if (event.key === "Delete" || event.key === "Backspace") deleteSelection();
  else if (event.key === "Escape") {
    selection = undefined;
    client.send({ type: "cancel-jump" });
    updateSelectionOverlay();
  }
}

function buildPatternShelf(): void {
  elements.patterns.replaceChildren();
  for (const pattern of STAMP_PATTERNS) {
    const button = document.createElement("button");
    button.type = "button";
    button.className = "pattern-card";
    button.setAttribute("aria-label", `Use ${pattern.name} as stamp`);
    button.setAttribute("aria-pressed", String(pattern === selectedPattern));
    const preview = document.createElement("span");
    preview.className = "pattern-preview";
    appendPatternPreview(preview, patternCells(pattern));
    const label = document.createElement("span");
    const name = document.createElement("strong");
    name.textContent = pattern.name;
    const category = document.createElement("small");
    category.textContent = pattern.category;
    label.append(name, category);
    const check = document.createElement("span");
    check.className = "pattern-card-check";
    check.textContent = "✓";
    button.append(preview, label, check);
    button.addEventListener("click", () => {
      selectedPattern = pattern;
      elements.patternName.textContent = pattern.name;
      elements.patterns.querySelectorAll<HTMLButtonElement>(".pattern-card").forEach((value) => {
        value.setAttribute("aria-pressed", String(value === button));
      });
      selectTool("stamp");
    });
    elements.patterns.append(button);
  }
}

function buildWorldChooser(): void {
  elements.worldPatterns.replaceChildren();
  for (const pattern of WORLD_PATTERNS) {
    const button = document.createElement("button");
    button.type = "button";
    button.className = "world-pattern-card";
    button.setAttribute("aria-label", `Start ${pattern.name}`);
    const preview = document.createElement("span");
    preview.className = "world-preview";
    appendPatternPreview(preview, patternCells(pattern));
    const copy = document.createElement("span");
    copy.className = "world-card-copy";
    const text = document.createElement("span");
    const tag = document.createElement("span");
    tag.className = "world-card-tag";
    tag.textContent = pattern.category;
    const name = document.createElement("strong");
    name.textContent = pattern.name;
    const description = document.createElement("small");
    description.textContent = pattern.description;
    text.append(tag, name, description);
    const arrow = document.createElement("span");
    arrow.className = "world-card-arrow";
    arrow.setAttribute("aria-hidden", "true");
    arrow.textContent = "→";
    copy.append(text, arrow);
    button.append(preview, copy);
    button.addEventListener("click", () => beginNewWorld(pattern));
    elements.worldPatterns.append(button);
  }
}

function openNewWorldChooser(): void {
  if (lifecycleRequestId !== undefined || elements.newWorldDialog.open) return;
  elements.newWorldDialog.showModal();
  elements.worldPatterns.querySelector<HTMLButtonElement>("button")?.focus();
}

function beginNewWorld(pattern: LifePattern, action: "initialize" | "new" = "new"): void {
  frameOnNextUpdate = true;
  selection = undefined;
  selectTool("pencil");
  const requestId = pattern.rle
    ? client.send({ type: "new-world-rle", source: pattern.rle, name: pattern.name })
    : client.send({ type: "new-world", cells: pointsToArray(pattern.cells ?? []) });
  beginLifecycle(requestId, pattern.name, action);
  if (elements.newWorldDialog.open) elements.newWorldDialog.close();
}

function beginNewWorldRle(source: string, name: string): void {
  frameOnNextUpdate = true;
  selection = undefined;
  selectTool("pencil");
  beginLifecycle(client.send({ type: "new-world-rle", source, name }), name, "new");
  if (elements.newWorldDialog.open) elements.newWorldDialog.close();
}

function restartWorld(): void {
  if (lifecycleRequestId !== undefined) return;
  frameOnNextUpdate = true;
  selection = undefined;
  beginLifecycle(client.send({ type: "reset" }), worldName, "restart");
}

function beginLifecycle(requestId: number, nextName: string, action: "initialize" | "new" | "restart" | "seed"): void {
  lifecycleRequestId = requestId;
  pendingWorldName = nextName;
  lifecycleAction = action;
  setLifecycleBusy(true);
}

function completeLifecycle(): void {
  const action = lifecycleAction;
  if (pendingWorldName) worldName = pendingWorldName;
  updateWorldIdentity();
  cancelLifecycle();
  if (action === "new") {
    announce(`${worldName} started at generation zero.`);
    toast(`${worldName} is ready.`);
  } else if (action === "restart") {
    announce(`${worldName} restarted at generation zero.`);
    toast(`${worldName} restarted.`);
  } else if (action === "seed") {
    announce("The current state is now the restart point.");
    toast("Restart point updated.");
  }
}

function cancelLifecycle(): void {
  lifecycleRequestId = undefined;
  pendingWorldName = undefined;
  lifecycleAction = undefined;
  setLifecycleBusy(false);
}

function setLifecycleBusy(busy: boolean): void {
  elements.studio.setAttribute("aria-busy", String(busy));
  for (const control of [elements.newWorld, elements.restart, elements.play, elements.step, elements.generation]) {
    control.disabled = busy;
  }
}

function updateWorldIdentity(): void {
  elements.worldName.textContent = worldName;
  elements.worldName.parentElement?.setAttribute("title", `Current world: ${worldName}`);
}

function openInspector(title: string): void {
  elements.inspectorTitle.textContent = title;
  elements.studio.classList.remove("panel-collapsed");
  elements.openSettings.setAttribute("aria-expanded", "true");
}

function closeInspector(): void {
  elements.studio.classList.add("panel-collapsed");
  elements.openSettings.setAttribute("aria-expanded", "false");
  elements.openSettings.focus({ preventScroll: true });
}

function patternCells(pattern: LifePattern): Point[] {
  if (pattern.cells) return [...pattern.cells];
  return parseRlePreview(pattern.rle ?? "");
}

function parseRlePreview(source: string): Point[] {
  const lines = source.split(/\r?\n/);
  const headerIndex = lines.findIndex((line) => /^\s*x\s*=/.test(line));
  if (headerIndex < 0) return [];
  const body = lines.slice(headerIndex + 1).filter((line) => !line.trimStart().startsWith("#")).join("");
  const cells: Point[] = [];
  let x = 0;
  let y = 0;
  let count = 0;
  for (const token of body) {
    if (token >= "0" && token <= "9") {
      count = count * 10 + Number(token);
      continue;
    }
    const run = count || 1;
    count = 0;
    if (token === "o") {
      for (let offset = 0; offset < run; offset += 1) cells.push([BigInt(x + offset), BigInt(y)]);
      x += run;
    } else if (token === "b") {
      x += run;
    } else if (token === "$") {
      y += run;
      x = 0;
    } else if (token === "!") {
      break;
    }
  }
  return cells;
}

function appendPatternPreview(preview: HTMLElement, cells: readonly Point[]): void {
  if (cells.length === 0) {
    preview.classList.add("empty-preview");
    return;
  }
  const minX = cells.reduce((value, [x]) => x < value ? x : value, cells[0]?.[0] ?? 0n);
  const minY = cells.reduce((value, [, y]) => y < value ? y : value, cells[0]?.[1] ?? 0n);
  const maxX = cells.reduce((value, [x]) => x > value ? x : value, minX);
  const maxY = cells.reduce((value, [, y]) => y > value ? y : value, minY);
  const width = Number(maxX - minX + 1n);
  const height = Number(maxY - minY + 1n);
  const size = Math.max(2, Math.min(7, Math.floor(72 / Math.max(width, height, 1))));
  for (const [x, y] of cells) {
    const cell = document.createElement("i");
    cell.style.left = `${(Number(x - minX) + 0.5) / width * 100}%`;
    cell.style.top = `${(Number(y - minY) + 0.5) / height * 100}%`;
    cell.style.width = `${size}px`;
    cell.style.height = `${size}px`;
    cell.style.transform = "translate(-50%, -50%)";
    preview.append(cell);
  }
}

async function openSelectedFile(asStamp: boolean): Promise<void> {
  const input = asStamp ? elements.stampFileInput : elements.fileInput;
  const file = input.files?.[0];
  input.value = "";
  if (!file) return;
  const source = await file.text();
  if (asStamp) {
    client.send({ type: "import-rle-stamp", source, name: file.name, targetX: camera.anchorX, targetY: camera.anchorY });
    selectTool("stamp");
  } else {
    beginNewWorldRle(source, file.name.replace(/\.rle$/i, ""));
  }
}

async function dropRle(event: DragEvent): Promise<void> {
  event.preventDefault();
  elements.world.classList.remove("drop-target");
  const file = event.dataTransfer?.files[0];
  if (!file) return;
  const point = canvasPoint(event);
  const target = camera.screenToCell(point.x, point.y, elements.world.clientWidth, elements.world.clientHeight);
  client.send({ type: "import-rle-stamp", source: await file.text(), name: file.name, targetX: target[0], targetY: target[1] });
}

function downloadRle(rle: string): void {
  const url = URL.createObjectURL(new Blob([rle], { type: "text/plain;charset=utf-8" }));
  const link = document.createElement("a");
  link.href = url;
  link.download = `life-studio-gen-${frame?.generation ?? 0n}.rle`;
  link.click();
  setTimeout(() => URL.revokeObjectURL(url), 0);
}

function scheduleSave(): void {
  if (!initialRestoreComplete) return;
  elements.saveState.textContent = "Saving…";
  if (saveTimer !== undefined) clearTimeout(saveTimer);
  saveTimer = window.setTimeout(requestSnapshotSave, 650);
}

function requestSnapshotSave(): void {
  if (!initialRestoreComplete) return;
  if (saveTimer !== undefined) clearTimeout(saveTimer);
  saveTimer = undefined;
  client.send({ type: "request-snapshot" });
}

async function persistSnapshot(generation: bigint, seed: BigInt64Array, cells: BigInt64Array): Promise<void> {
  try {
    await saveDocument({
      schemaVersion: 1,
      savedAt: Date.now(),
      worldName,
      generation,
      seed,
      cells,
      camera: camera.snapshot(),
      visuals,
      historyBudgetMiB,
      playbackRate,
      randomSeed,
    });
    elements.saveState.textContent = "Saved locally";
  } catch (error) {
    elements.saveState.textContent = "Save failed";
    toast(`Autosave failed: ${message(error)}`, "warning");
  }
}

function restorePreferences(saved: StudioDocumentV1): void {
  visuals = { ...saved.visuals, reducedMotion: systemReducedMotion.matches };
  historyBudgetMiB = isHistoryBudget(saved.historyBudgetMiB) ? saved.historyBudgetMiB : 128;
  playbackRate = saved.playbackRate === "max" ? "max" : clamp(saved.playbackRate, 1, 240);
  randomSeed = saved.randomSeed;
  elements.visualGrid.checked = visuals.grid;
  elements.visualGlow.checked = visuals.glow;
  elements.visualBirths.checked = visuals.births;
  elements.visualTrails.checked = visuals.trails;
  elements.historyBudget.value = String(historyBudgetMiB);
  elements.speed.value = String(playbackRate);
  elements.randomSeed.value = String(randomSeed);
}

function updateReadouts(summary: TimelineSummary): void {
  if (!frame) return;
  elements.population.textContent = frame.population.toLocaleString();
  elements.generation.value = frame.generation.toString();
  elements.timelineGeneration.textContent = `Gen ${frame.generation.toLocaleString()}`;
  elements.timeline.min = "0";
  elements.timeline.max = String(summary.length);
  elements.timeline.value = String(summary.position);
  elements.timelineRange.textContent = summary.length === 0
    ? "Only current state retained"
    : `${summary.earliestGeneration.toLocaleString()}–${summary.latestGeneration.toLocaleString()} · ${summary.length.toLocaleString()} exact entries${summary.hasRewindGap ? " · earlier history evicted" : ""}`;
  const usedMiB = summary.usedBytes / (1024 * 1024);
  const budgetMiB = summary.budgetBytes / (1024 * 1024);
  elements.memoryFill.style.width = `${Math.min(100, summary.usedBytes / summary.budgetBytes * 100)}%`;
  elements.memoryLabel.textContent = `${formatMemory(usedMiB)} / ${budgetMiB.toFixed(0)} MiB`;
  elements.timeline.title = summary.discontinuities.length > 0
    ? `${summary.discontinuities.length} Hashlife discontinuity checkpoint(s)`
    : "Exact per-generation history";
}

function updateSelectionOverlay(): void {
  if (!selection) {
    elements.selection.hidden = true;
    return;
  }
  const [left, top] = camera.cellToScreen(selection.minX, selection.minY, elements.world.clientWidth, elements.world.clientHeight);
  const [right, bottom] = camera.cellToScreen(selection.maxX + 1n, selection.maxY + 1n, elements.world.clientWidth, elements.world.clientHeight);
  elements.selection.hidden = false;
  elements.selection.style.left = `${left}px`;
  elements.selection.style.top = `${top}px`;
  elements.selection.style.width = `${right - left}px`;
  elements.selection.style.height = `${bottom - top}px`;
  elements.selectionLabel.textContent = `${selectionWidth(selection)} × ${selectionHeight(selection)}${pointerOperation?.kind === "move-selection" && pointerOperation.copy ? " · copy" : ""}`;
}

function updateBrushHalo(x: number, y: number): void {
  const visible = selectedTool === "pencil" || selectedTool === "eraser" || selectedTool === "stamp";
  elements.brushHalo.hidden = !visible;
  if (!visible) return;
  elements.brushHalo.style.left = `${x}px`;
  elements.brushHalo.style.top = `${y}px`;
  const size = Math.max(5, camera.zoom * (selectedTool === "stamp" ? 1.5 : 1));
  elements.brushHalo.style.width = `${size}px`;
  elements.brushHalo.style.height = `${size}px`;
  elements.brushHalo.style.borderColor = selectedTool === "eraser" ? "var(--danger)" : "var(--accent)";
}

function updateJumpLabel(target: bigint): void {
  const elapsed = Math.max(0, performance.now() - jumpStartedAt) / 1000;
  elements.jumpLabel.textContent = `Hashlife → generation ${target.toLocaleString()} · ${elapsed.toFixed(1)}s`;
}

function closeJumpOverlay(): void {
  elements.jumpOverlay.hidden = true;
  if (jumpTimer !== undefined) clearInterval(jumpTimer);
  jumpTimer = undefined;
}

function setRendererStatus(label: string, state: "ready" | "fallback"): void {
  elements.rendererStatus.className = `renderer-chip renderer-status ${state}`;
  required<HTMLElement>("#renderer-status span").textContent = label;
  elements.rendererStatus.title = state === "fallback" ? "Canvas fallback active; click to retry WebGPU" : "WebGPU renderer active";
}

function dismissHint(): void {
  elements.firstRunHint.classList.add("dismissed");
}

function toast(text: string, kind: "normal" | "warning" = "normal"): void {
  const item = document.createElement("div");
  item.className = `toast ${kind}`;
  item.textContent = text;
  elements.toasts.append(item);
  setTimeout(() => item.remove(), visuals.reducedMotion ? 5000 : 4200);
}

function announce(text: string): void {
  elements.announcer.textContent = "";
  requestAnimationFrame(() => { elements.announcer.textContent = text; });
}

function cellsInside(cells: BigInt64Array, bounds: Selection): Point[] {
  const result: Point[] = [];
  for (let index = 0; index < cells.length; index += 2) {
    const x = cells[index] ?? 0n;
    const y = cells[index + 1] ?? 0n;
    if (x >= bounds.minX && x <= bounds.maxX && y >= bounds.minY && y <= bounds.maxY) result.push([x, y]);
  }
  return result;
}

function pointsToArray(points: readonly Point[]): BigInt64Array {
  const values = new BigInt64Array(points.length * 2);
  points.forEach(([x, y], index) => {
    values[index * 2] = x;
    values[index * 2 + 1] = y;
  });
  return values;
}

function checkedPoint(x: bigint, y: bigint): Point {
  const min = -(1n << 63n);
  const max = (1n << 63n) - 1n;
  if (x < min || x > max || y < min || y > max) throw new RangeError("The edit exceeds the signed 64-bit world boundary.");
  return [x, y];
}

function boundsFromPoints(left: Point, right: Point): Selection {
  return {
    minX: left[0] < right[0] ? left[0] : right[0],
    minY: left[1] < right[1] ? left[1] : right[1],
    maxX: left[0] > right[0] ? left[0] : right[0],
    maxY: left[1] > right[1] ? left[1] : right[1],
  };
}

function contains(bounds: Selection, [x, y]: Point): boolean {
  return x >= bounds.minX && x <= bounds.maxX && y >= bounds.minY && y <= bounds.maxY;
}

function selectionWidth(bounds: Selection | undefined): string {
  return bounds ? (bounds.maxX - bounds.minX + 1n).toLocaleString() : "0";
}

function selectionHeight(bounds: Selection | undefined): string {
  return bounds ? (bounds.maxY - bounds.minY + 1n).toLocaleString() : "0";
}

function pointKey([x, y]: Point): string {
  return `${x},${y}`;
}

function canvasPoint(event: MouseEvent | PointerEvent | WheelEvent | DragEvent): { x: number; y: number } {
  const bounds = elements.world.getBoundingClientRect();
  return { x: event.clientX - bounds.left, y: event.clientY - bounds.top };
}

function isTypingTarget(target: EventTarget | null): boolean {
  return target instanceof HTMLInputElement || target instanceof HTMLSelectElement || target instanceof HTMLTextAreaElement;
}

function isHistoryBudget(value: number): value is HistoryBudgetMiB {
  return (HISTORY_BUDGETS_MIB as readonly number[]).includes(value);
}

function required<T extends Element>(selector: string): T {
  const element = document.querySelector<T>(selector);
  if (!element) throw new Error(`Required UI element is missing: ${selector}`);
  return element;
}

function formatRate(value: number): string {
  if (!Number.isFinite(value) || value <= 0) return "0";
  return value >= 100 ? value.toFixed(0) : value.toFixed(1);
}

function formatMemory(value: number): string {
  return value < 0.1 ? "<0.1 MiB" : `${value.toFixed(1)} MiB`;
}

function clamp(value: number, min: number, max: number): number {
  return Math.min(max, Math.max(min, Number.isFinite(value) ? value : min));
}

function message(error: unknown): string {
  return error instanceof Error ? error.message : String(error);
}

function startHeartbeat(): void {
  if (!(["127.0.0.1", "localhost"] as string[]).includes(location.hostname)) return;
  const beat = () => { void fetch("/__heartbeat", { method: "POST", cache: "no-store", keepalive: true }).catch(() => undefined); };
  beat();
  window.setInterval(beat, 5_000);
}

type PointerOperation =
  | { kind: "pan"; lastX: number; lastY: number }
  | { kind: "paint"; alive: boolean; cells: Map<string, Point> }
  | { kind: "select"; start: Point }
  | { kind: "move-selection"; start: Point; copy: boolean };
