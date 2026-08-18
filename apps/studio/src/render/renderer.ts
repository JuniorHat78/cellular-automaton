import type { Camera } from "./camera.js";

export interface SimulationFrame {
  generation: bigint;
  population: number;
  cells: BigInt64Array;
  born: BigInt64Array;
  died: BigInt64Array;
  receivedAt: number;
}

export interface VisualSettings {
  grid: boolean;
  glow: boolean;
  births: boolean;
  trails: boolean;
  reducedMotion: boolean;
}

export interface Renderer {
  readonly kind: "webgpu" | "canvas2d";
  render(frame: SimulationFrame, camera: Camera, settings: VisualSettings): void;
  resize(): void;
  destroy(): void;
}

export interface RendererCallbacks {
  onDeviceLost(): void;
  onWarning(message: string): void;
}

export function cellKey(x: bigint, y: bigint): string {
  return `${x},${y}`;
}

export function isPairInSortedArray(values: BigInt64Array, x: bigint, y: bigint): boolean {
  let low = 0;
  let high = values.length / 2 - 1;
  while (low <= high) {
    const middle = Math.floor((low + high) / 2);
    const currentX = values[middle * 2] ?? 0n;
    const currentY = values[middle * 2 + 1] ?? 0n;
    if (currentX === x && currentY === y) return true;
    if (currentX < x || (currentX === x && currentY < y)) low = middle + 1;
    else high = middle - 1;
  }
  return false;
}
