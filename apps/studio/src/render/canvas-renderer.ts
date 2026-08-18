import type { Camera } from "./camera.js";
import { isPairInSortedArray, type Renderer, type SimulationFrame, type VisualSettings } from "./renderer.js";

const COLORS = {
  background: "#05080a",
  grid: "rgba(80, 126, 137, 0.16)",
  alive: "#69e5ee",
  birth: "#ff806e",
  death: "#a97bff",
};

export class CanvasRenderer implements Renderer {
  readonly kind = "canvas2d" as const;
  readonly #canvas: HTMLCanvasElement;
  readonly #context: CanvasRenderingContext2D;

  constructor(canvas: HTMLCanvasElement) {
    const context = canvas.getContext("2d", { alpha: false });
    if (!context) throw new Error("Canvas 2D is unavailable");
    this.#canvas = canvas;
    this.#context = context;
    this.resize();
  }

  resize(): void {
    const scale = Math.min(devicePixelRatio, 2);
    const width = Math.max(1, Math.floor(this.#canvas.clientWidth * scale));
    const height = Math.max(1, Math.floor(this.#canvas.clientHeight * scale));
    if (this.#canvas.width !== width || this.#canvas.height !== height) {
      this.#canvas.width = width;
      this.#canvas.height = height;
    }
  }

  render(frame: SimulationFrame, camera: Camera, settings: VisualSettings): void {
    this.resize();
    const context = this.#context;
    const width = this.#canvas.clientWidth;
    const height = this.#canvas.clientHeight;
    const scale = this.#canvas.width / width;
    context.setTransform(scale, 0, 0, scale, 0, 0);
    context.fillStyle = COLORS.background;
    context.fillRect(0, 0, width, height);

    if (settings.grid && camera.zoom >= 6) this.#drawGrid(camera, width, height);

    const age = settings.reducedMotion ? Number.POSITIVE_INFINITY : performance.now() - frame.receivedAt;
    const birthActive = settings.births && age < 140;
    const trailActive = settings.trails && age < 180;
    const inset = camera.zoom >= 4 ? Math.max(0.5, camera.zoom * 0.06) : 0;
    const size = Math.max(1, camera.zoom - inset * 2);
    const bounds = camera.visibleBounds(width, height);

    context.shadowBlur = settings.glow && camera.zoom >= 3 && frame.population < 250_000 ? Math.min(8, camera.zoom * 0.3) : 0;
    for (let index = 0; index < frame.cells.length; index += 2) {
      const x = frame.cells[index] ?? 0n;
      const y = frame.cells[index + 1] ?? 0n;
      if (x < bounds.minX || x > bounds.maxX || y < bounds.minY || y > bounds.maxY) continue;
      const born = birthActive && isPairInSortedArray(frame.born, x, y);
      context.fillStyle = born ? COLORS.birth : COLORS.alive;
      context.shadowColor = context.fillStyle;
      const [screenX, screenY] = camera.cellToScreen(x, y, width, height);
      context.fillRect(screenX + inset, screenY + inset, size, size);
    }

    if (trailActive) {
      context.shadowBlur = 0;
      context.globalAlpha = Math.max(0, 1 - age / 180) * 0.72;
      context.fillStyle = COLORS.death;
      for (let index = 0; index < frame.died.length; index += 2) {
        const x = frame.died[index] ?? 0n;
        const y = frame.died[index + 1] ?? 0n;
        const [screenX, screenY] = camera.cellToScreen(x, y, width, height);
        context.fillRect(screenX + inset, screenY + inset, size, size);
      }
      context.globalAlpha = 1;
    }
  }

  destroy(): void {}

  #drawGrid(camera: Camera, width: number, height: number): void {
    const context = this.#context;
    const topLeft = camera.screenToCell(0, 0, width, height);
    const start = camera.cellToScreen(topLeft[0], topLeft[1], width, height);
    context.beginPath();
    for (let x = start[0]; x <= width; x += camera.zoom) {
      context.moveTo(Math.round(x) + 0.5, 0);
      context.lineTo(Math.round(x) + 0.5, height);
    }
    for (let y = start[1]; y <= height; y += camera.zoom) {
      context.moveTo(0, Math.round(y) + 0.5);
      context.lineTo(width, Math.round(y) + 0.5);
    }
    context.strokeStyle = COLORS.grid;
    context.lineWidth = 1;
    context.stroke();
  }
}
